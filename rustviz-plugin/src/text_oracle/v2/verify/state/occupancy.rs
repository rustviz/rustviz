//! A value can be present even if using it would fail borrow checking.
//! Occupancy alone makes no prediction about access. The separate
//! entry-field proof requires a readable and writable primitive field.
use super::*;
use crate::row_space::RowOf;
use rustc_mir_dataflow::impls::MaybeStorageLive;

impl<'tcx> State<'_, 'tcx> {
    // There is no binding to read from. A visible literal, or the
    // result of a call with a moved field, can nevertheless still
    // own something. Keep the same all-cuts proof as for a binding.
    fn temporary_owner(&self, c:&Compiler<'_, 'tcx>, q:Place<'tcx>)->Option<Named>{
        let local=q.as_local()?;
        let &[def]=c.definitions.get(&local)?.as_slice() else{return None};
        let mut place=if let Some(owner)=c.literal_product(def,q) {
            owner
        } else {
            let (owner,_,_)=c.temporary_result(def,local)?;
            if owner.ty!=Category::Value || c.iterators.contains(&local) ||
                !q.ty(c.mir,c.tcx).ty.needs_drop(c.tcx,c.mir.typing_env(c.tcx)) ||
                !self.md.moves.iter().any(|m|{
                    let part=self.md.move_paths[m.path].place;
                    part.local==local && !part.projection.is_empty() && !part.is_indirect()
                }) {return None}
            owner
        };
        place.name="this temporary".into();
        Some(place)
    }

    fn partial_temporary(&mut self,c:&Compiler<'_, 'tcx>,owner:&Named,paths:&[MovePathIndex],
        run:&BTreeSet<Location>)->Option<Access>{
        // A missing payload can also mean the other variant ran.
        // Require a move on every predecessor at every visible cut.
        let mut parts=paths.iter().skip(1).copied().filter(|&i|{
            let p=self.md.move_paths[i].place;
            if p.projection.iter().any(|e|!matches!(e,ProjectionElem::Field(..)|ProjectionElem::Downcast(..))) {
                return false
            }
            run.iter().all(|&at|{
                self.dead.seek_before_primary_effect(at);
                self.seek(at,false);
                !self.dead.get().contains(p.local) && self.init.get().contains(paths[0])
                    && !self.uninit.get().contains(paths[0]) && self.uninit.get().contains(i)
                    && !self.init.get().contains(i) && self.definitely_moved(c,i,at)
            })
        });
        let path=parts.next()?;
        if parts.next().is_some(){return None}
        let missing=c.temporary_member(self.md.move_paths[path].place,owner)?;
        Some(Access::Partial{missing,readable:None})
    }

    fn not_assigned(&self, c: &Compiler<'_, 'tcx>, l: Local, point: Location) -> bool {
        let mut seen = BTreeSet::new();
        let mut work = vec![point];
        let mut live = false;
        while let Some(at) = work.pop() {
            if !seen.insert(at) {
                continue;
            }
            let Some(prev) = c.prev.get(&at).filter(|v| !v.is_empty()) else {
                return false;
            };
            for &p in prev {
                if self.md.init_loc_map[p]
                    .iter()
                    .any(|&i| self.md.move_paths[self.md.inits[i].path].place.local == l)
                {
                    return false;
                }
                if matches!(c.mir[p.block].statements.get(p.statement_index).map(|s|&s.kind),
                    Some(StatementKind::StorageLive(x)) if *x==l)
                {
                    live = true;
                } else {
                    work.push(p)
                }
            }
        }
        live
    }

    pub(in super::super) fn occupancy(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        requests: &[Request],
        proofs: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
    ) {
        let rows = extra.rows;
        let mut covered: BTreeSet<_> = proofs.iter().map(|p| p.node).collect();
        let cuts = Self::visible_cuts(c, rows);
        if extra.timeline {
            self.writable_fields(c, nodes, extra, &cuts);
        }
        let mut storage = None;
        for r in requests {
            if covered.contains(&r.node) {
                continue;
            }
            if extra.timeline {
                if self.shadowed_rail(c, nodes, r, extra).is_some() {
                    continue;
                }
                if let Some(p)=self.entry_denial(c,nodes,r,extra,&cuts)
                    .or_else(||nodes.get(r.node).and_then(|&n|self.column_partial(c,n,r,extra,&cuts))){
                    proofs.push(p);
                    covered.insert(r.node);
                    continue;
                }
            }
            let subject = match &r.question {
                Question::Access(p) | Question::MergedAccess(p, _) => p,
                _ => continue,
            };
            let Some(n) = nodes.get(r.node) else { continue };
            if !matches!(
                n.attribute("data-rv-state"),
                Some("full_privilege" | "full_privilege_uninit")
            ) {
                continue;
            }
            let row = |key| n.attribute(key)?.parse::<usize>().ok();
            let (Some(a), Some(z)) = (row("data-rv-line"), row("data-rv-line-end")) else {
                continue;
            };
            let Some(q) = Self::product_place(c, subject) else {
                if let Some(proof) = self.returned_field(c, r, *n, proofs, a, z) {
                    proofs.push(proof);
                    covered.insert(r.node);
                    continue;
                }
                // A reference field column denotes a *place*. Retain
                // its declaration even when a direct use of the field
                // would extend a region or the reference was repointed.
                if n.attribute("data-rv-state")!=Some("full_privilege") ||
                    c.shadowed.contains(&subject.local) || !matches!(subject.projection.first(),Some(crate::facts::EndProjection::Deref)) ||
                    !matches!(subject.projection.last(),Some(crate::facts::EndProjection::Field(_))){continue}
                let Some(root)=c.named(Place::from(subject.local)) else{continue};
                if !matches!(root.ty,Category::MutRef|Category::SharedRef){continue}
                let Some(q)=Self::typed_fields(c,Place::from(subject.local),&subject.projection,true) else{continue};
                let Some(place)=c.named(q).filter(|v|v.id==*subject) else{continue};
                let ty=q.ty(c.mir,c.tcx).ty;
                let copy=c.tcx.type_is_copy_modulo_regions(c.mir.typing_env(c.tcx),c.tcx.erase_and_anonymize_regions(ty));
                // A drawn projection can extend to the scope exit even
                // after its parent reference has had its last use.
                // Only label a straight suffix of the actual return
                // block, with a proved direct use on the top row.
                let after_direct_use=proofs.iter().find_map(|p| {
                    let Fact::CallerBoundary{holder,boundary:Boundary::Direct,..}=&p.fact else{return None};
                    if holder.id!=root.id || p.arm.is_some() || p.cue.is_some(){return None}
                    let MarkWitness::Edge(at,next)=p.domain.witness else{return None};
                    let bb=&c.mir[at.block];
                    if next!=at.successor_within_block() ||
                        !matches!(bb.terminator().kind,TerminatorKind::Return){return None}
                    let span=c.mir.source_info(at).span.source_callsite();
                    let end=bb.terminator().source_info.span.source_callsite();
                    if span.is_dummy() || end.is_dummy() ||
                        rows.get(&c.tcx.end_row_of(span).0)?.0!=a ||
                        rows.get(&c.tcx.end_row_of(end).0)?.0!=z{return None}
                    Some((at.block.index(),at.statement_index))
                });
                // Only the entry gap. No reference is followed through
                // a later assignment, branch, loan or nested projection.
                let entry_read_write=after_direct_use.is_none() && z==a+1 &&
                    root.ty==Category::MutRef && copy && ty.is_primitive() &&
                    c.mir.args_iter().any(|l|l==q.local) &&
                    c.tcx.hir_maybe_body_owned_by(c.mir.source.def_id().expect_local()).is_some_and(|body|{
                        let start=body.value.span;
                        !start.is_dummy() && !start.from_expansion() &&
                            rows.get(&c.tcx.row_of(start).0).is_some_and(|r|r.0==a)
                    }) && match q.projection[..] {
                        [ProjectionElem::Deref,ProjectionElem::Field(i,_)]=>{
                            let ty::Ref(_,decl,_) = c.mir.local_decls[q.local].ty.kind() else{continue};
                            matches!(decl.kind(),ty::Adt(adt,_) if adt.is_struct() && !adt.repr().packed()
                                && adt.non_enum_variant().fields[i].vis.is_accessible_from(c.mir.source.def_id(),c.tcx))
                        }
                        _=>false,
                    } && c.mir[START_BLOCK].statements.first().is_some_and(|s|{
                        let src=s.source_info.span;
                        !src.from_expansion() && !src.is_dummy() && rows.get(&c.tcx.row_of(src).0).is_some_and(|r|r.0==z)
                            && matches!(&s.kind, StatementKind::Assign(b) if matches!(&b.1,
                                Rvalue::BinaryOp(_,ops) if matches!(ops.0,Operand::Copy(p) if p==q) || matches!(ops.1,Operand::Copy(p) if p==q)))
                    });
                let fact=Fact::Access{place,access:Access::FieldOfReference{root,after_direct_use,entry_read_write},
                    span:SpanProof{samples:0,cyclic:false,filtered:false},copy,owned_type:None,
                    holder:None,readable_fields:vec![],gap:None,iterator:false,cleanup_holder:None};
                proofs.push(Proven{execution:Default::default(),last_read:None,contrast:None,both:None,approach:None,
                    node:r.node,domain:r.domain.clone(),departure:None,route:vec![],arm:None,cue:None,expansion:None,capture:None,
                    fact,evidence:format!("declared projection {q:?} through {:?}{}",c.mir.local_decls[subject.local].ty,if entry_read_write{"; direct primitive field of a mutable parameter at START_BLOCK before the first read"}else{""}),
                    order:(0,0,0),context:r.folded.clone()});
                covered.insert(r.node);
                continue;
            };
            if a > z
                || q.projection
                    .iter()
                    .any(|e| !matches!(e, ProjectionElem::Field(..)))
            {
                continue;
            }
            let binding=c.named(q);
            let temporary=binding.is_none();
            let Some(mut place) = binding.or_else(||self.temporary_owner(c,q)) else {
                continue;
            };
            if c.shadowed.contains(&q.local) {
                let Some(name) = c.names.get(&q.local) else {
                    continue;
                };
                let decl = c.mir.local_decls[q.local].source_info.span;
                if decl.is_dummy() || decl.from_expansion() {
                    continue;
                }
                let Some(&(line, _)) = rows.get(&c.tcx.row_of(decl).0) else {
                    continue;
                };
                if c.names.iter().any(|(&l, n)| {
                    l != q.local
                        && n == name
                        && rows
                            .get(
                                &c.tcx
                                    .row_of(c.mir.local_decls[l].source_info.span.source_callsite())
                                    .0,
                            )
                            .is_some_and(|&(other, _)| other == line)
                }) {
                    continue;
                }
                place.name = format!("{} from L{line}", place.name);
            }
            let Some(paths) = self.field_paths(q).filter(|v| !v.is_empty()) else {
                continue;
            };
            let Some((mut run, mut span)) = Self::sampling_points(c, &r.domain.witness) else {
                continue;
            };
            if run.is_empty() {
                continue;
            }
            // Include the complete visit and every independent cut
            // at the source boundaries painted by this piece.
            for (_, points) in cuts.range(a..z) {
                // An arm-local has no storage on the other arm.
                // Only exclude a cut proved to be wholly outside
                // this binding's storage lifetime. An ambiguous
                // cut is still included and fails the must check.
                for &point in points {
                    if run.contains(&point) {
                        continue;
                    }
                    self.dead.seek_before_primary_effect(point);
                    if self.dead.get().contains(q.local) {
                        let live = storage.get_or_insert_with(|| {
                            MaybeStorageLive::new(std::borrow::Cow::Owned(
                                always_storage_live_locals(c.mir),
                            ))
                            .iterate_to_fixpoint(c.tcx, c.mir, None)
                            .into_results_cursor(c.mir)
                        });
                        live.seek_before_primary_effect(point);
                        if !live.get().contains(q.local) {
                            continue;
                        }
                    }
                    run.insert(point);
                }
            }
            if run
                .iter()
                .any(|&p| !c.reachable.contains(&p) || c.mir[p.block].is_cleanup)
            {
                continue;
            }
            let (mut present, mut empty) = (true, true);
            for &p in &run {
                self.dead.seek_before_primary_effect(p);
                if self.dead.get().contains(q.local) {
                    present = false;
                    empty = false;
                    break;
                }
                // This check only reads initialization. Access and
                // loan restrictions each seek their own borrow cursor.
                self.init.seek_before_primary_effect(p);
                self.uninit.seek_before_primary_effect(p);
                present &= paths
                    .iter()
                    .all(|&k| self.init.get().contains(k) && !self.uninit.get().contains(k));
                empty &= paths
                    .iter()
                    .all(|&k| !self.init.get().contains(k) && self.uninit.get().contains(k));
                if !present && !empty {
                    break;
                }
            }
            let t = q.ty(c.mir, c.tcx).ty;
            let access = if present {
                match t.kind() {
                    ty::Ref(..) => Access::ReferenceSlot,
                    ty::Adt(d, _) if d.is_union() => continue,
                    _ => Access::Initialized,
                }
            } else if temporary {
                let Some(access)=self.partial_temporary(c,&place,&paths,&run) else{continue};
                if extra.timeline && r.domain.view==View::Borrowck {
                    // The field has gone on every live part of the stroke.
                    // Only the whole owner loses its unbroken rails.
                    let _ = extra.partial_owner(nodes,*n,c.mir.source.def_id().index.as_u32(),&place.id);
                }
                access
            } else if empty && q.as_local().is_some() {
                if run.iter().all(|&p| self.not_assigned(c, q.local, p)) {
                    Access::NotYet
                } else if run
                    .iter()
                    .all(|&p| self.moved_on_entries(c, paths[0], p, false))
                {
                    Access::Moved { possible: false }
                } else {
                    continue;
                }
            } else {
                continue;
            };
            let owned_type = match t.kind() {
                ty::Adt(d, _) => Some(c.tcx.item_name(d.did()).to_string()),
                ty::Bool | ty::Char | ty::Int(_) | ty::Uint(_) | ty::Float(_) => {
                    Some(t.to_string())
                }
                ty::Tuple(fields) if !fields.is_empty() => Some("tuple".to_owned()),
                ty::Array(..) => Some("array".to_owned()),
                _ => None,
            };
            let copy = c.tcx.type_is_copy_modulo_regions(
                c.mir.typing_env(c.tcx),
                c.tcx.erase_and_anonymize_regions(t),
            );
            let mut domain = r.domain.clone();
            domain.witness = MarkWitness::Union(
                run.iter()
                    .map(|&p| MarkWitness::Point(Cut::Before(p)))
                    .collect(),
            );
            domain.window = Window::At;
            span.samples = run.len();
            let fact = Fact::Access {
                place,
                access,
                span,
                copy,
                owned_type,
                holder: None,
                readable_fields: vec![],
                gap: None,
                iterator: false,
                cleanup_holder: None,
            };
            proofs.push(Proven{execution:Default::default(),last_read:None,contrast:None,both:None,approach:None,
                node:r.node,domain,departure:None,route:vec![],arm:None,cue:None,expansion:None,capture:None,
                fact,evidence:format!("{q:?}, all {paths:?} present={present} empty={empty} on {} live cuts in L{a}..L{z}",run.len()),
                order:(0,0,0),context:r.folded.clone()});
            covered.insert(r.node);
        }
    }
}
