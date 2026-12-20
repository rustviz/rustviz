//! A folded collection-to-binding arrow abbreviates two separate
//! operations. Establish the iterator setup once per loop entrance,
//! then the actual binding on the Some edge of Iterator::next.
//! Never identify the collection loan with the yielded reference.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Must pass the setup assignment on every path from entry.
    // Iterate over predecessors to a fixed point, including back edges.
    pub(super) fn setup_dominates(&self, setup: Location, next: Location) -> bool {
        let mut seen = BTreeSet::new();
        let mut todo = vec![next];
        let mut reached = false;
        while let Some(at) = todo.pop() {
            if at == setup {
                reached = true;
                continue;
            }
            if at == START_BLOCK.start_location() {
                return false;
            }
            if !seen.insert(at) {
                continue;
            }
            if let Some(prev) = self.prev.get(&at) {
                todo.extend(prev)
            }
        }
        reached
    }
    fn for_input(&self, call: Location, p: Place<'tcx>) -> Option<Place<'tcx>> {
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(_),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if args.len() != 1
            || args[0].node.place() != Some(p)
            || !self.mir[call.block]
                .terminator()
                .source_info
                .span
                .is_desugaring(rustc_span::DesugaringKind::ForLoop)
            || !self.tcx.is_lang_item(
                func.const_fn_def()?.0,
                rustc_hir::LangItem::IntoIterIntoIter,
            )
        {
            return None;
        }
        Some(*destination)
    }
    // Consuming Vec<&T> also gives a shared reference on each
    // iteration. Distinguish it from IntoIterator for &Vec<T> by
    // checking the actual receiver type, never the yielded type alone.
    pub(super) fn reference_iteration(&self, at: Location, p: Place<'tcx>) -> Option<Location> {
        let (iter, _, next) = self.item(at, p)?;
        let (call, input) = self.iteration_origin(iter, next)?;
        matches!(input.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,_,m) if !m.is_mut())
            .then_some(call)
    }

    // Iterator::next itself always returns an Option. Only the type
    // passed to IntoIterator proves that this loop has at most one item.
    pub(super) fn option_iteration(&self, head: (Location, Location)) -> Option<Location> {
        let next = self.checked_next(head, true)?;
        let TerminatorKind::Call { args, .. } = self.term(next)? else {
            return None;
        };
        let iter = transfer::iterator(self.mir, next, args.first()?.node.place()?.as_local()?)?;
        let (call, input) = self.iteration_origin(iter, next)?;
        let ty = input.ty(self.mir, self.tcx).ty;
        let ty = match *ty.kind() {
            ty::Ref(_, inner, _) => inner,
            _ => ty,
        };
        let ty::Adt(adt, _) = ty.kind() else { return None };
        self.tcx.is_lang_item(adt.did(), rustc_hir::LangItem::Option).then_some(call)
    }

    fn iteration_origin(&self, iter: Local, next: Location) -> Option<(Location, Place<'tcx>)> {
        let &[store] = self.definitions.get(&iter)?.as_slice() else {
            return None;
        };
        let (dst, Rvalue::Use(Operand::Move(product))) = self.assignment(store)? else {
            return None;
        };
        if dst.as_local() != Some(iter) || !self.setup_dominates(store, next) {
            return None;
        }
        let call = self.relay_def(*product, store)?;
        let TerminatorKind::Call { args, .. } = self.term(call)? else {
            return None;
        };
        let input = args.first()?.node.place()?;
        (self.for_input(call, input)? == *product).then_some((call, input))
    }

    pub(super) fn loop_input(&self, at: Location, temp: Place<'tcx>) -> Option<BorrowUse> {
        let into = self.consumer(at, temp)?;
        self.for_input(into, temp)?;
        Some(BorrowUse::Loop {
            passed: PlaceId::new(self.tcx, temp),
            into,
        })
    }
    pub(super) fn loop_setup(
        &self,
        at: Location,
        tmp: Place<'tcx>,
        setup: &mut Vec<Location>,
    ) -> Option<(Place<'tcx>, Option<String>)> {
        let call = self.consumer(at, tmp)?;
        setup.push(call);
        if let Some(iter) = self.for_input(call, tmp) {
            return Some((iter, None));
        }
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(_),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if args.len() != 1 || args[0].node.place() != Some(tmp) {
            return None;
        }
        let (maker, callee, product) = if self
            .tcx
            .trait_of_assoc(func.const_fn_def()?.0)
            .is_some_and(|d| {
                let lang = self.tcx.lang_items();
                [lang.deref_trait(), lang.deref_mut_trait()].contains(&Some(d))
            }) {
            let (borrow, _, true) = self.projected_use(*destination, call)? else {
                return None;
            };
            let passed = self.assignment(borrow)?.0;
            let maker = self.consumer(borrow, passed)?;
            let TerminatorKind::Call {
                func,
                args,
                destination,
                target: Some(_),
                ..
            } = self.term(maker)?
            else {
                return None;
            };
            if args.len() != 1 || args[0].node.place() != Some(passed) {
                return None;
            }
            setup.extend([borrow, maker]);
            (maker, func, *destination)
        } else {
            (call, func, *destination)
        };
        if self.mir[maker.block]
            .terminator()
            .source_info
            .span
            .from_expansion()
        {
            return None;
        }
        let into = self.consumer(maker, product)?;
        setup.push(into);
        Some((
            self.for_input(into, product)?,
            Some(self.callee(maker, callee)?),
        ))
    }
    pub(super) fn yielded(
        &self,
        at: Location,
        from: &Target,
        to: &Target,
        r: &Request,
    ) -> Option<(Fact, Vec<Location>, (Location, Location), Cue)> {
        let (Target::Place(column), Target::Place(binding)) = (from, to) else {
            return None;
        };
        if !binding.projection.is_empty()
            || r.folded.as_slice() != [Cut::At(at)]
            || !r.anchors.is_empty()
            || !matches!(r.domain.mark, MarkRef::Arrow(_))
        {
            return None;
        }
        let (tmp, Rvalue::Ref(_, k, p)) = self.assignment(at)? else {
            return None;
        };
        let kind = match k {
            BorrowKind::Shared => LoanKind::Shared,
            BorrowKind::Mut { .. } => LoanKind::Mutable,
            _ => return None,
        };
        let source = self.named(*p)?;
        if !column.contains(&source.id) {
            return None;
        }
        let &[store] = self.definitions.get(&binding.local)?.as_slice() else {
            return None;
        };
        let (dest, Rvalue::Use(op)) = self.assignment(store)? else {
            return None;
        };
        if !self.place_matches(to, *dest) || !self.reachable.contains(&store) {
            return None;
        }
        let dest = self.named(*dest)?;
        if !matches!(
            (dest.ty, op),
            (Category::SharedRef, Operand::Copy(_)) | (Category::MutRef, Operand::Move(_))
        ) {
            return None;
        }
        let (iter, item, next) = self.item(store, op.place()?)?;
        let (split, leg) = self.branch(store)?;
        let cue = self.cue(split, leg)?;
        if !matches!(
            &cue,
            Cue::Enum {
                choice: Choice::Next(_),
                ..
            }
        ) {
            return None;
        }
        self.run(leg, store)?;
        let &[bind] = self.definitions.get(&iter)?.as_slice() else {
            return None;
        };
        let (var, Rvalue::Use(input)) = self.assignment(bind)? else {
            return None;
        };
        if var.as_local() != Some(iter) || !self.setup_dominates(bind, next) {
            return None;
        }
        let mut setup = vec![at];
        let (product, adapter) = self.loop_setup(at, *tmp, &mut setup)?;
        let into = *setup.last()?;
        if input.place() != Some(product)
            || self.definitions.get(&product.as_local()?)?.as_slice() != [into]
        {
            return None;
        }
        self.straight(into, bind)?;
        let mut pos = into;
        while pos != bind {
            let &[step] = self.next.get(&pos)?.as_slice() else {
                return None;
            };
            if step != bind {
                let stmt = self.mir[step.block].statements.get(step.statement_index)?;
                match stmt.kind {
                    StatementKind::StorageDead(l) | StatementKind::StorageLive(l)
                        if l != product.local => {}
                    StatementKind::PlaceMention(_) | StatementKind::Nop => {}
                    _ => return None,
                }
            }
            pos = step;
        }
        setup.push(bind);
        let fact = Fact::Yielded {
            source,
            kind_of_input: kind,
            dest,
            adapter,
            iterator: PlaceId::local(iter),
            item: item.id,
            setup,
        };
        Some((fact, vec![next, split, leg, store], (split, leg), cue))
    }
}


// An arbitrary IntoIterator can produce references to unrelated
// objects. "The next element" needs the library's concrete collection
// and its standard iteration path, including any slice adjustment.
impl Compiler<'_, '_>{
    pub(super) fn element_of_collection(&self,p:&Proven)->Option<()>{
        use rustc_hir::LangItem;
        let Fact::Yielded{source,kind_of_input,dest,adapter,setup,..}=&p.fact else{return None};
        let (&start,rest)=setup.split_first()?;
        let (first,Rvalue::Ref(_,kind,root))=self.assignment(start)? else{return None};
        if self.named(*root).as_ref()!=Some(source) ||
            !matches!((kind,kind_of_input,dest.ty),
                (BorrowKind::Mut{..},LoanKind::Mutable,Category::MutRef)|
                (BorrowKind::Shared,LoanKind::Shared,Category::SharedRef)){return None}
        let mutable=*kind_of_input==LoanKind::Mutable;
        let element=match root.ty(self.mir,self.tcx).ty.kind(){
            ty::Adt(d,a) if self.tcx.is_diagnostic_item(rustc_span::sym::Vec,d.did())=>a.type_at(0),
            ty::Slice(t)|ty::Array(t,_)=>*t,
            _=>return None
        };
        if !matches!(self.mir.local_decls[dest.id.local].ty.kind(),ty::Ref(_,t,m) if
            m.is_mut()==mutable && *t==element){return None}
        let [middle @ ..,into,_]=rest else{return None};
        let supplied=match middle{
            [] if adapter.is_none()=>*first,
            [prefix @ ..,maker]=>{
                let input=match prefix{
                    []=>*first,
                    [deref,read]=>{
                        let TerminatorKind::Call{func,destination,args,..}=self.term(*deref)? else{return None};
                        if !self.tcx.is_lang_item(self.tcx.trait_of_assoc(func.const_fn_def()?.0)?,if mutable{LangItem::DerefMut}else{LangItem::Deref})
                            || args.first()?.node.place()!=Some(*first){return None}
                        let (place,Rvalue::Ref(_,_,q))=self.assignment(*read)? else{return None};
                        if destination.as_local()!=Some(q.local) || q.projection[..]!=[ProjectionElem::Deref]{return None}
                        *place
                    }
                    _=>return None
                };
                let TerminatorKind::Call{func,args,destination,..}=self.term(*maker)? else{return None};
                let id=func.const_fn_def()?.0;
                let expected=if mutable{"iter_mut"}else{"iter"};
                if self.tcx.trait_of_assoc(id).is_some() || id.krate!=self.tcx.lang_items().sized_trait()?.krate
                    || self.tcx.opt_item_name(id)?.as_str()!=expected || adapter.as_deref()!=Some(expected)
                    || args.first()?.node.place()!=Some(input) ||
                    !matches!(input.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,t,m) if
                        m.is_mut()==mutable && matches!(t.kind(),ty::Slice(x) if *x==element)){return None}
                *destination
            }
            _=>return None
        };
        self.for_input(*into,supplied)?;
        Some(())
    }
}
