//! Some NLL drops open into a decision tree. In particular an enum
//! field can live inside a tuple behind a Box and a drop flag. A
//! parent bit in MoveData cannot tell us which field actually drops.
//! Replay rustc with unique source scopes, retaining the *graph* of
//! operations generated from each specific NLL Drop. Built lazily.
use super::*;

pub(super) struct Replay<'tcx> {
    body: Body<'tcx>,
    groups: BTreeMap<Location, BTreeSet<BasicBlock>>,
    calls: BTreeMap<Location, (BasicBlock, BasicBlock)>,
    copies: BTreeMap<Local, (BasicBlock, Place<'tcx>)>,
    pointers: BTreeMap<Local, (BasicBlock, Place<'tcx>)>,
}

impl<'tcx> Replay<'tcx> {
    pub(super) fn new(c: &Compiler<'_, 'tcx>) -> Option<Self> {
        use rustc_hir::def::DefKind;
        let def = c.mir.source.def_id();
        if !matches!(
            c.tcx.def_kind(def),
            DefKind::Fn | DefKind::AssocFn | DefKind::Closure
        ) {
            return None;
        }
        if c.tcx.is_coroutine(def)
            && (c.async_frame().is_none()
                || c.mir
                    .basic_blocks
                    .iter()
                    .any(|bb| matches!(bb.terminator().kind, TerminatorKind::Yield { .. })))
        {
            return None;
        }
        let mut body = c.mir.clone();
        let mut marks = BTreeMap::new();
        for (bb, data) in body
            .basic_blocks
            .as_mut_preserves_cfg()
            .iter_enumerated_mut()
        {
            let t = data.terminator_mut();
            if !matches!(
                t.kind,
                TerminatorKind::Drop { .. }
                    | TerminatorKind::Call {
                        target: None,
                        unwind: UnwindAction::Cleanup(_),
                        ..
                    }
            ) {
                continue;
            }
            let parent = t.source_info.scope;
            let mut scope = body.source_scopes[parent].clone();
            scope.parent_scope = Some(parent);
            t.source_info.scope = body.source_scopes.push(scope);
            marks.insert(t.source_info.scope.index(), c.mir.terminator_loc(bb));
        }
        rustc_mir_transform::run_analysis_to_runtime_passes(c.tcx, &mut body);
        let mut groups = BTreeMap::<_, BTreeSet<_>>::new();
        let mut calls = BTreeMap::new();
        let mut copies = BTreeMap::new();
        let mut pointers = BTreeMap::new();
        let limit = c.mir.local_decls.len();
        for (bb, data) in traversal::preorder(&body) {
            let t = data.terminator();
            if let Some(&at) = marks.get(&t.source_info.scope.index()) {
                if let TerminatorKind::Call {
                    target: None,
                    unwind: UnwindAction::Cleanup(first),
                    ..
                } = t.kind
                {
                    if !data.is_cleanup && calls.insert(at, (bb, first)).is_some() {
                        return None;
                    }
                } else if data.is_cleanup == c.mir[at.block].is_cleanup {
                    groups.entry(at).or_default().insert(bb);
                }
            }
            for s in &data.statements {
                if !marks.contains_key(&s.source_info.scope.index()) {
                    continue;
                }
                let StatementKind::Assign(a) = &s.kind else {
                    continue;
                };
                let Some(l) = a.0.as_local().filter(|x| x.index() >= limit) else {
                    continue;
                };
                match a.1 {
                    Rvalue::Use(Operand::Copy(p))
                        if p.is_indirect() || p.ty(&body, c.tcx).ty.is_box() =>
                    {
                        if copies.insert(l, (bb, p)).is_some() {
                            return None;
                        }
                    }
                    Rvalue::Cast(CastKind::Transmute, Operand::Copy(p), ty) => {
                        let [prefix @ .., ProjectionElem::Field(i, _), ProjectionElem::Field(j, _)] =
                            &p.projection[..]
                        else {
                            continue;
                        };
                        if i.index() != 0 || j.index() != 0 {
                            continue;
                        }
                        let owner = Place {
                            local: p.local,
                            projection: c.tcx.mk_place_elems(prefix),
                        };
                        let Some(inner) = owner.ty(&body, c.tcx).ty.boxed_ty() else {
                            continue;
                        };
                        if ty != ty::Ty::new_imm_ptr(c.tcx, inner) || body.local_decls[l].ty != ty {
                            continue;
                        }
                        if pointers.insert(l, (bb, owner)).is_some() {
                            return None;
                        }
                    }
                    _ => (),
                }
            }
        }
        Some(Self {
            body,
            groups,
            calls,
            copies,
            pointers,
        })
    }

    // Invert only projections that rustc introduced inside this
    // operation. A fresh pointer from a different Box cannot stand
    // in for the value that the original Drop named.
    fn recover(
        &self,
        c: &Compiler<'_, 'tcx>,
        set: &BTreeSet<BasicBlock>,
        bb: BasicBlock,
        mut q: Place<'tcx>,
    ) -> Option<Place<'tcx>> {
        let ty = q.ty(&self.body, c.tcx).ty;
        let mut here = bb;
        let mut visited = BTreeSet::new();
        while q.local.index() >= c.mir.local_decls.len() {
            if !visited.insert(q.local)
                || !matches!(q.projection.first(), Some(ProjectionElem::Deref))
            {
                return None;
            }
            let &(source, p) = self
                .pointers
                .get(&q.local)
                .or_else(|| self.copies.get(&q.local))?;
            if !set.contains(&source)
                || source != here && !self.body.basic_blocks.dominators().dominates(source, here)
            {
                return None;
            }
            q = p.project_deeper(&q.projection[..], c.tcx);
            here = source;
        }
        let erase = |x| c.tcx.erase_and_anonymize_regions(x);
        (erase(q.ty(c.mir, c.tcx).ty) == erase(ty)).then_some(q)
    }

    fn allocation(&self, c: &Compiler<'_, 'tcx>, bb: BasicBlock) -> Option<Place<'tcx>> {
        let data = &self.body[bb];
        let t = data.terminator();
        let TerminatorKind::Call {
            func,
            args,
            target: Some(_),
            ..
        } = &t.kind
        else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        let Operand::Move(receiver) = arg.node else {
            return None;
        };
        let last = data.statements.last()?;
        let StatementKind::Assign(a) = &last.kind else {
            return None;
        };
        let Rvalue::Ref(_, BorrowKind::Mut { .. }, owner) = a.1 else {
            return None;
        };
        let (method, _) = func.const_fn_def()?;
        (c.tcx
            .is_lang_item(c.tcx.trait_of_assoc(method)?, rustc_hir::LangItem::Drop)
            && last.source_info.scope == t.source_info.scope
            && receiver == a.0
            && receiver.as_local()?.index() >= c.mir.local_decls.len()
            && owner.ty(&self.body, c.tcx).ty.is_box())
        .then_some(owner)
    }

    fn label(
        &self,
        c: &Compiler<'_, 'tcx>,
        p: &PlaceId,
        q: Place<'tcx>,
        temp: bool,
    ) -> Option<Named> {
        let place = Place {
            local: q.local,
            projection: c
                .tcx
                .mk_place_elems(q.projection.get(..p.projection.len())?),
        };
        if PlaceId::new(c.tcx, place) != *p
            || !place
                .ty(c.mir, c.tcx)
                .ty
                .needs_drop(c.tcx, c.mir.typing_env(c.tcx))
        {
            return None;
        }
        if let Some((base, ProjectionElem::Downcast(_, v))) = place.iter_projections().last() {
            let ty::Adt(adt, _) = base.ty(c.mir, c.tcx).ty.kind() else {
                return None;
            };
            let root = Place {
                local: base.local,
                projection: c.tcx.mk_place_elems(base.projection),
            };
            let name = c.named(root)?.name;
            if temp || !adt.is_enum() {
                return None;
            }
            return Some(Named {
                id: p.clone(),
                ty: Category::Value,
                components: vec![],
                name: format!("the {} variant of {name}", adt.variant(v).name),
            });
        }
        if temp && !c.iterators.contains(&p.local) {
            if c.mir.local_decls[p.local].is_user_variable()
                || p.local.index() <= c.mir.arg_count
                || c.raw.mir.names.contains_key(&p.local.as_u32())
            {
                return None;
            }
            return c.name_projection(place, 0, "this temporary".into());
        }
        if let Some(l) = place.as_local() {
            c.parameter(l)
        } else {
            c.named(place)
        }
    }

    fn successors(&self, b: BasicBlock) -> Vec<BasicBlock> {
        self.body[b]
            .terminator()
            .successors()
            .filter(|&s| self.body[s].is_cleanup == self.body[b].is_cleanup)
            .collect()
    }

    pub(super) fn drop_at(
        &self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        p: &PlaceId,
        temp: bool,
        exit: Option<Location>,
    ) -> Option<(Fact, String)> {
        let TerminatorKind::Drop { place: base, .. } = *c.term(at)? else {
            return None;
        };
        if !PlaceId::new(c.tcx, base).contains(p) {
            return None;
        }
        let set = self.groups.get(&at)?;
        let cleanup = self.body[*set.first()?].is_cleanup;
        let entries: Vec<_> = set
            .iter()
            .copied()
            .filter(|&b| {
                b == START_BLOCK
                    || self.body.basic_blocks.predecessors()[b]
                        .iter()
                        .any(|x| !set.contains(x))
            })
            .collect();
        let entry = *entries.first()?;
        let unwind = if cleanup {
            let call = exit?;
            let TerminatorKind::Call {
                target: None,
                unwind: UnwindAction::Cleanup(original),
                ..
            } = *c.term(call)?
            else {
                return None;
            };
            let &(runtime_call, start) = self.calls.get(&call)?;
            if entries.len() != 1 || !self.all_cleanup(start, entry) {
                return None;
            }
            Some(Cleanup {
                entry: loc(original.start_location()),
                runtime_call: runtime_call.as_u32(),
            })
        } else {
            None
        };
        let mut candidates = vec![];
        for &b in set {
            let (q, allocation) = match self.body[b].terminator().kind {
                TerminatorKind::Drop { place, .. } => (place, false),
                _ => {
                    if let Some(q) = self.allocation(c, b) {
                        (q, true)
                    } else {
                        continue;
                    }
                }
            };
            let Some(q) = self.recover(c, set, b, q) else {
                continue;
            };
            let id = PlaceId::new(c.tcx, q);
            if p.contains(&id) || !allocation && id.contains(p) && q.as_local().is_some() {
                candidates.push((p != &id, b, q, id, allocation));
            }
        }
        let (parts, block, q, retained, allocation) =
            candidates.into_iter().min_by_key(|e| (e.0, e.1))?;
        let (place, parent) = if retained != *p && retained.contains(p) {
            // Whole structural drop glue visits each owned field.
            // Reject variants, unions, ManuallyDrop and custom Drop.
            if temp || q.as_local() != Some(p.local) {
                return None;
            }
            let mut field = q;
            for e in &p.projection {
                let crate::facts::EndProjection::Field(i) = e else {
                    return None;
                };
                let i = rustc_abi::FieldIdx::from_usize(*i);
                let t = match field.ty(c.mir, c.tcx).ty.kind() {
                    ty::Adt(adt, args)
                        if adt.is_struct() && !adt.has_dtor(c.tcx) && !adt.is_manually_drop() =>
                    {
                        adt.non_enum_variant().fields.get(i)?.ty(c.tcx, args)
                    }
                    ty::Tuple(ts) => *ts.get(i.index())?,
                    _ => return None,
                };
                field = field.project_deeper(&[ProjectionElem::Field(i, t)], c.tcx);
            }
            (self.label(c, p, field, false)?, Some(c.named(q)?))
        } else {
            (self.label(c, p, q, temp)?, None)
        };
        // Prove postdominance in the generated normal subgraph. Do not
        // count an unwind from an earlier destructor as a normal skip.
        let mut must = BTreeSet::from([block]);
        loop {
            let old = must.len();
            for &b in set {
                let next = self.successors(b);
                if !next.is_empty() && next.iter().all(|n| must.contains(n)) {
                    must.insert(b);
                }
            }
            if must.len() == old {
                break;
            }
        }
        let mut tests = vec![];
        let mut flag = false;
        let mut variant = false;
        let mut work = entries.clone();
        let mut visited = BTreeSet::new();
        while let Some(b) = work.pop() {
            if !set.contains(&b) || !visited.insert(b) || b == block {
                continue;
            }
            let data = &self.body[b];
            match &data.terminator().kind {
                TerminatorKind::Goto { .. } | TerminatorKind::Drop { .. } => (),
                TerminatorKind::Call { .. } => {
                    self.allocation(c, b)?;
                }
                TerminatorKind::SwitchInt { discr, targets, .. } => {
                    let l = discr.place()?.as_local()?;
                    if l.index() < c.mir.local_decls.len() {
                        return None;
                    }
                    let next = targets.all_targets();
                    if !must.contains(&b) && next.iter().any(|n| must.contains(n)) {
                        tests.push(b.as_u32());
                        if self.body.local_decls[l].ty.is_bool()
                            && must.contains(&targets.target_for_value(1))
                            && !must.contains(&targets.target_for_value(0))
                        {
                            flag = true;
                        } else {
                            let StatementKind::Assign(a) = &data.statements.last()?.kind else {
                                return None;
                            };
                            let Rvalue::Discriminant(src) = a.1 else {
                                return None;
                            };
                            let base = self.recover(c, set, b, src)?;
                            let id = PlaceId::new(c.tcx, base);
                            if a.0.as_local() != Some(l) || !id.contains(&retained) {
                                return None;
                            }
                            variant = true;
                        }
                    }
                }
                _ => return None,
            }
            work.extend(self.successors(b));
        }
        if !visited.contains(&block) {
            return None;
        }
        let required = entries.iter().all(|b| must.contains(b));
        if !required && tests.is_empty() {
            return None;
        }
        let how = if let Some(owner) = parent {
            if !required {
                return None;
            }
            Lowering::Member { owner }
        } else if parts {
            if required {
                Lowering::Parts
            } else {
                Lowering::ConditionalParts
            }
        } else if allocation {
            if required {
                Lowering::Allocation
            } else if flag {
                Lowering::ConditionalAllocation
            } else {
                return None;
            }
        } else if required {
            Lowering::Whole
        } else if flag {
            Lowering::Flag
        } else if variant {
            Lowering::Discriminant
        } else {
            return None;
        };
        let evidence = format!(
            "{at:?} {:?}, retained {block:?} {:?}, entries {entries:?} tests {tests:?}, {how:?}",
            c.term(at)?,
            self.body[block].terminator().kind
        );
        let decision = DropDecision::Runtime {
            how,
            retained,
            entry: entry.as_u32(),
            tests,
            cleanup: unwind,
        };
        Some((
            Fact::Drop {
                place,
                decision,
                block: block.as_u32(),
                flag,
                temporary: temp,
                exit: exit.map(loc),
                leg: None,
            },
            evidence,
        ))
    }
    fn all_cleanup(&self, start: BasicBlock, entry: BasicBlock) -> bool {
        let mut must = BTreeSet::from([entry]);
        let mut work = vec![entry];
        while let Some(b) = work.pop() {
            for &prev in &self.body.basic_blocks.predecessors()[b] {
                if self.body[prev].is_cleanup
                    && !must.contains(&prev)
                    && self.successors(prev).iter().all(|s| must.contains(s))
                {
                    must.insert(prev);
                    work.push(prev);
                }
            }
        }
        must.contains(&start)
    }
}

impl<'tcx> Replay<'tcx> {
    // Negative cleanup facts have no positive Drop credit. For an
    // enum argument, follow the entry discriminant independently for
    // every variant. Accept only whole moves or moves of *all* fields.
    // Also require an empty destructor group after elaboration. A
    // missing tag alone would be no evidence at all.
    pub(super) fn skipped_payload(
        &self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        p: &PlaceId,
    ) -> Option<(Fact, String)> {
        use crate::facts::EndProjection;
        let TerminatorKind::Drop {
            place: base,
            replace: false,
            ..
        } = *c.term(at)?
        else {
            return None;
        };
        let l = base.as_local()?;
        if p.local != l || !c.reachable.contains(&at) {
            return None;
        }
        let set = self.groups.get(&at)?;
        let blocks = set.iter().map(|b| b.as_u32()).collect::<Vec<_>>();
        let mut moves = vec![];
        let (place, variant) = match &p.projection[..] {
            [] => {
                if !c.mir.args_iter().any(|x| x == l)
                    || c.exposed.contains(&l)
                    || set.iter().any(|&b| {
                        !matches!(
                            self.body[b].terminator().kind,
                            TerminatorKind::SwitchInt { .. } | TerminatorKind::Goto { .. }
                        )
                    })
                {
                    return None;
                }
                let ty::Adt(adt, _) = base.ty(c.mir, c.tcx).ty.kind() else {
                    return None;
                };
                if !adt.is_enum() || adt.has_dtor(c.tcx) || adt.variants().len() < 2 {
                    return None;
                }
                let test = c.mir.terminator_loc(START_BLOCK);
                let TerminatorKind::SwitchInt { discr, targets } = c.term(test)? else {
                    return None;
                };
                let StatementKind::Assign(a) = &c.mir[START_BLOCK].statements.last()?.kind else {
                    return None;
                };
                if discr.place() != Some(a.0)
                    || !matches!(a.1,Rvalue::Discriminant(x) if x==base)
                    || c.definitions.contains_key(&l)
                {
                    return None;
                }
                for (v, d) in adt.discriminants(c.tcx) {
                    let mut pos = targets.target_for_value(d.val).start_location();
                    let mut seen = BTreeSet::new();
                    let mut remaining: BTreeSet<_> = adt.variant(v).fields.indices().collect();
                    let mut moved = false;
                    while !remaining.is_empty() || !moved {
                        if pos == at || !seen.insert(pos) {
                            return None;
                        }
                        if let Some((dst, rv)) = c.assignment(pos) {
                            if dst.local == l {
                                return None;
                            }
                            if let Rvalue::Use(Operand::Move(q)) = rv {
                                if q.local == l {
                                    match &q.projection[..] {
                                        [] => remaining.clear(),
                                        [ProjectionElem::Downcast(_, i), ProjectionElem::Field(f, _)]
                                            if *i == v && remaining.remove(f) =>
                                        {
                                            ()
                                        }
                                        _ => return None,
                                    }
                                    moved = true;
                                    moves.push(format!("{pos:?} {q:?}"));
                                }
                            }
                        }
                        pos = *c
                            .next
                            .get(&pos)?
                            .iter()
                            .find(|&&z| c.real_edge(pos, z) && c.only_return(pos, z))?;
                    }
                }
                (c.parameter(l)?, None)
            }
            [EndProjection::Deref, EndProjection::Downcast(v)] => {
                // An unconditional Box destructor is distinct from
                // dropping its payload. Follow this discriminant's
                // actual target, requiring other variants to take
                // a different route containing the payload drop.
                let inner = base.ty(c.mir, c.tcx).ty.boxed_ty()?;
                let ty::Adt(adt, _) = inner.kind() else {
                    return None;
                };
                if !adt.is_enum() || adt.has_dtor(c.tcx) {
                    return None;
                }
                let i = rustc_abi::VariantIdx::from_usize(*v);
                let name = adt.variants().get(i)?.name.to_string();
                let tag = adt.discriminant_for_variant(c.tcx, i).val;
                let place = base.project_deeper(&[ProjectionElem::Deref], c.tcx);
                let mut selected = None;
                for &b in set {
                    let data = &self.body[b];
                    let TerminatorKind::SwitchInt { discr, targets } = &data.terminator().kind
                    else {
                        continue;
                    };
                    let Some(StatementKind::Assign(a)) = data.statements.last().map(|s| &s.kind)
                    else {
                        continue;
                    };
                    let Rvalue::Discriminant(src) = a.1 else {
                        continue;
                    };
                    if discr.place() != Some(a.0) || self.recover(c, set, b, src)? != place {
                        continue;
                    }
                    let skip = targets.target_for_value(tag);
                    if !set.contains(&skip) || self.allocation(c, skip)? != base {
                        return None;
                    }
                    let other = targets
                        .all_targets()
                        .iter()
                        .copied()
                        .find(|&x| x != skip && set.contains(&x))?;
                    let TerminatorKind::Drop {
                        place: q, target, ..
                    } = self.body[other].terminator().kind
                    else {
                        return None;
                    };
                    if self.recover(c, set, other, q)? != place || target != skip {
                        return None;
                    }
                    if selected.replace((b, skip, other)).is_some() {
                        return None;
                    }
                }
                let (b, skip, other) = selected?;
                // Every incoming route first checks the variant or
                // takes a flag shortcut straight to the allocation.
                let mut safe = BTreeSet::from([b, skip]);
                loop {
                    let old = safe.len();
                    for &n in set {
                        if safe.contains(&n) || n == other {
                            continue;
                        }
                        if !matches!(
                            self.body[n].terminator().kind,
                            TerminatorKind::SwitchInt { .. } | TerminatorKind::Goto { .. }
                        ) {
                            return None;
                        }
                        let successors = self.successors(n);
                        if !successors.is_empty() && successors.iter().all(|x| safe.contains(x)) {
                            safe.insert(n);
                        }
                    }
                    if safe.len() == old {
                        break;
                    }
                }
                if set.iter().any(|&x| x != other && !safe.contains(&x)) {
                    return None;
                }
                if self.body.basic_blocks.predecessors()[other]
                    .iter()
                    .any(|&x| x != b)
                {
                    return None;
                }
                (c.named(place)?, Some(name))
            }
            _ => return None,
        };
        let ops = set
            .iter()
            .map(|&b| format!("{b:?} {:?}", self.body[b].terminator().kind))
            .collect::<Vec<_>>()
            .join(", ");
        let evidence = format!("{at:?} {base:?} no payload {variant:?}, {ops}, {moves:?}");
        Some((
            Fact::NoPayload {
                place,
                variant,
                blocks,
                moves,
            },
            evidence,
        ))
    }
}
