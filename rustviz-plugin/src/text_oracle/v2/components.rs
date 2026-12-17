//! Compiler operations behind the teaching obligations. A shared
//! surface is never evidence by itself. Only a printed, verified
//! statement naming this destination at this occurrence can cover it.
//! In particular a reservation does not establish activation.
use super::*;
use rustc_borrowck::consumers::TwoPhaseActivation;
use rustc_middle::mir::{StatementKind, TerminatorKind};

pub(super) fn required(tcx: TyCtxt<'_>, facts: &CrateFacts, audit: &svg::Audit) -> Value {
    let mut out = vec![];
    let mut at_site = BTreeMap::<_, Vec<_>>::new();
    for (i, p) in audit.printed.iter().enumerate() {
        let body = p.domain().body.def_index();
        if let Some(at) = p.last_read {
            at_site.entry((body, at)).or_default().push((i, p));
        }
        // A shared lexical end has an explicit point for every
        // StorageDead. Index only those points, never a nearby row.
        if matches!(p.fact(),Fact::StorageEnd{parameter:false,initialized:Some(true),..}){
            if let MarkWitness::Union(ws)=&p.domain().witness{
                for point in ws{
                    if let MarkWitness::Point(Cut::At(at))=point{
                        if p.context().contains(&Cut::At(*at)){
                            at_site.entry((body,*at)).or_default().push((i,p));
                        }
                    }
                }
            }
        }
        let at = match p.domain().witness {
            MarkWitness::Point(Cut::At(at)) | MarkWitness::Edge(at, _) => at,
            _ => continue,
        };
        at_site.entry((body, at)).or_default().push((i, p));
    }
    let xy = |l: Location| [l.block.as_u32(), l.statement_index as u32];
    for product in &facts.bodies {
        let body = product.def_id.index.as_u32();
        let raw = crate::portable::get_body_with_borrowck_facts(tcx, product.def_id.expect_local());
        let mir = &raw.body;
        // One end may cover several proved edges at a fold. Index all
        // of them by the exact BorrowSet identity and both endpoints.
        let loans = raw.borrow_set.location_map();
        let mut ends = BTreeMap::new();
        for (i, p) in audit.printed.iter().enumerate() {
            if p.domain().body.def_index() != body {
                continue;
            }
            match p.fact() {
                Fact::End { loan, .. } => {
                    let Some(key) = loan.index else { continue };
                    let Some((&issue, bd)) = loans.get_index(key) else {
                        continue;
                    };
                    if loan.issue != format!("{issue:?}")
                        || loan.source.id != PlaceId::new(tcx, bd.borrowed_place())
                        || loan.region != bd.region().as_u32()
                    {
                        continue;
                    }
                    let mut record = |w: &MarkWitness| {
                        if let MarkWitness::Edge(at, z) = *w {
                            ends.insert((at, z, key), i);
                        }
                    };
                    match &p.domain().witness {
                        MarkWitness::Union(edges) => edges.iter().for_each(record),
                        w => record(w),
                    }
                }
                _ => {}
            }
        }
        for &(at, to, key) in &product.checked_ends {
            let Some((_, bd)) = loans.get_index(key) else {
                continue;
            };
            out.push(json!({"body":body,"at":xy(at),"role":"LoanEnd","loan":key,
                "place":PlaceId::new(tcx,bd.borrowed_place()),"successor":xy(to),"proof":ends.get(&(at,to,key))}));
        }
        for (&at, &l) in &product.value_flow.storage_ends {
            let id = PlaceId::local(l);
            let proof = at_site
                .get(&(body, at))
                .and_then(|group| {
                    group.iter().find_map(|&(i, p)| {
                        matches!(p.fact(),Fact::StorageEnd{place,..} if place.id==id).then_some(i)
                    })
                })
                .or_else(|| {
                    // The successful continuation of a certified lexical
                    // destructor can also account for the end of storage.
                    audit.printed.iter().enumerate().find_map(|(i, p)| {
                        if p.domain().body.def_index() != body {
                            return None;
                        }
                        let MarkWitness::Point(Cut::At(start)) = p.domain().witness else {
                            return None;
                        };
                        let source = match p.fact() {
                            Fact::Drop {
                                scope_resource: Some(_),
                                place,
                                ..
                            }
                            | Fact::NoPayload {
                                place,
                                variant: None,
                                boxed: false,
                                ..
                            } => place,
                            _ => return None,
                        };
                        if source.id != id {
                            return None;
                        }
                        let TerminatorKind::Drop {
                            place,
                            target,
                            replace: false,
                            ..
                        } = mir[start.block].terminator().kind
                        else {
                            return None;
                        };
                        if place.as_local() != Some(l) || start != mir.terminator_loc(start.block) {
                            return None;
                        }
                        let mut bb = target;
                        let mut seen = std::collections::BTreeSet::new();
                        while seen.insert(bb) {
                            if bb == at.block {
                                return Some(i);
                            }
                            let TerminatorKind::Goto { target } = mir[bb].terminator().kind else {
                                return None;
                            };
                            bb = target;
                        }
                        None
                    })
                });
            out.push(json!({"body":body,"at":xy(at),"role":"ScopeEnd","place":id,"proof":proof}));
        }
        for (&at, (q, to)) in &product.value_flow.writes {
            if !matches!(
                q.projection.first(),
                Some(crate::facts::EndProjection::Deref)
            ) || !mir.local_decls[q.local].ty.is_ref()
            {
                continue;
            }
            let proof=at_site.get(&(body,at)).and_then(|records|records.iter().find_map(|&(i,p)|{
                if !matches!(p.domain().witness,MarkWitness::Point(Cut::At(x))|MarkWitness::Edge(x,_) if x==at){return None}
                match p.fact(){
                    Fact::IndirectWrite{slot,..} if slot==q && to.is_none()=>return Some(i),
                    Fact::WriteThrough{dest,closure,..} if dest.id==*q && to.is_none() &&
                        (closure.is_some() || mir.args_iter().any(|arg|arg==q.local) &&
                            !product.value_flow.reference_writes.iter().any(|w|w.site.at==at && w.target_local.is_some()))=>return Some(i),
                    _=>{}
                }
                let Fact::ReferentWrite{dest,target,..}=p.fact() else{return None};
                if dest.id!=*q || to.is_some() && !matches!(p.domain().witness,MarkWitness::Edge(a,z) if at==a && *to==Some(z)){
                    return None
                }
                product.value_flow.reference_writes.iter().all(|w|w.site.at!=at ||
                    w.target_local.is_none_or(|l|l==target.id.local && target.id.projection.is_empty())).then_some(i)
            }));
            out.push(json!({"body":body,"at":xy(at),"role":"ReferentWrite",
                "place":q,"successor":to.map(xy),"proof":proof}));
        }
        let guard_slots = product
            .value_flow
            .writes
            .iter()
            .filter_map(|(&at, (q, _))| {
                if !mir.local_decls[q.local].is_ref_for_guard() || !q.projection.is_empty() {
                    return None;
                }
                let StatementKind::Assign(data) =
                    &mir[at.block].statements.get(at.statement_index)?.kind
                else {
                    return None;
                };
                let rustc_middle::mir::Rvalue::Ref(
                    _,
                    rustc_middle::mir::BorrowKind::Shared,
                    source,
                ) = data.1
                else {
                    return None;
                };
                let base = PlaceId::new(tcx, source);
                let proof = at_site.get(&(body, at)).and_then(|group| {
                    group.iter().find_map(|&(i,p)|
                (matches!(p.fact(),Fact::Borrow{loan,usage:Some(BorrowUse::Guard{slot,..}),..}
                    if slot==q && loan.source.id==base) ||
                 matches!(p.fact(),Fact::GuardView{slot,source,..} if slot==q && *source==base)).then_some(i))
                });
                out.push(
                    json!({"body":body,"at":xy(at),"role":"GuardView","place":q,"proof":proof}),
                );
                Some((q.local, (at, proof)))
            })
            .collect::<BTreeMap<_, _>>();
        for limit in &product.reference_limits {
            let (at, l, to) = (limit.at, limit.local, limit.after);
            let proof = at_site.get(&(body, at)).and_then(|records| {
                records.iter().find_map(|&(i, p)| {
                    let q = PlaceId::local(l);
                    let direct = match p.fact() {
                        Fact::LastUse { holder, .. } | Fact::DirectLimit { holder, .. }
                            if holder.id == q =>
                        {
                            match p.domain().witness {
                                MarkWitness::Edge(a, b) => at == a && Some(b) == to,
                                MarkWitness::Point(Cut::At(a)) => at == a && to.is_none(),
                                _ => false,
                            }
                        }
                        Fact::CallerBoundary {
                            holder, boundary, ..
                        } if holder.id == q => {
                            (p.last_read == Some(at) && to.is_none())
                                || matches!(p.domain().witness,MarkWitness::Edge(a,b) if a==at &&
                          ((to.is_none() && matches!(boundary,Boundary::Direct)) ||
                           (to==Some(b) && matches!(boundary,Boundary::Leg|Boundary::Demand{branch:true,..}))))
                        }
                        _ => false,
                    };
                    direct.then_some(i)
                })
            });
            // The guard's debug entry denotes a compiler-created
            // view, not the student's later pattern variable. Require
            // both the named view and its end on this exact leg.
            let proof = proof.or_else(|| {
                let &(issue, Some(_)) = guard_slots.get(&l)? else {
                    return None;
                };
                let z = to?;
                audit.printed.iter().enumerate().find_map(|(i, p)| {
                    if p.domain().body.def_index() != body {
                        return None;
                    }
                    let Fact::End { loan, .. } = p.fact() else {
                        return None;
                    };
                    let edge =
                        |w: &MarkWitness| matches!(w,MarkWitness::Edge(a,b) if *a==at && *b==z);
                    let shown = match &p.domain().witness {
                        MarkWitness::Union(edges) => edges.iter().any(edge),
                        w => edge(w),
                    };
                    (shown && loan.issue == format!("{issue:?}")).then_some(i)
                })
            });
            out.push(json!({"body":body,"at":xy(at),
                "role":if to.is_some() && at==mir.terminator_loc(at.block) &&
                    matches!(mir[at.block].terminator().kind,TerminatorKind::FalseEdge{..}){
                    "CallerBoundary"
                }else if to.is_some(){"ReferenceBranch"}else{"ReferenceLastUse"},
                "place":PlaceId::local(l),"successor":to.map(xy),"proof":proof}));
        }
        for (&key, &at) in &product.activation_sites {
            let proof=at_site.get(&(body,at)).and_then(|records|records.iter().find_map(|&(i,p)|{
                let Fact::Activate{loan,..}=p.fact() else{return None};
                let (&issue,bd)=raw.borrow_set.location_map().get_index(key)?;
                (loan.index==Some(key) && loan.issue==format!("{issue:?}") &&
                 loan.region==bd.region().as_u32() && loan.source.id==PlaceId::new(tcx,bd.borrowed_place()) &&
                 matches!(bd.activation_location(),TwoPhaseActivation::ActivatedAt(x) if x==at)).then_some(i)
            }));
            out.push(json!({"body":body,"at":xy(at),"role":"Activation","loan":key,"proof":proof}));
        }
        for (&at, (dst, edge)) in &product.value_flow.writes {
            let mut reference = None;
            if let Some(StatementKind::Assign(a)) = mir[at.block]
                .statements
                .get(at.statement_index)
                .map(|s| &s.kind)
            {
                if let rustc_middle::mir::Rvalue::Ref(_, kind, base) = a.1 {
                    if *dst == PlaceId::new(tcx, a.0)
                        && !matches!(kind, rustc_middle::mir::BorrowKind::Fake(_))
                    {
                        let source = PlaceId::new(tcx, base);
                        let key = loans.get_index_of(&at);
                        let reserve = loans.get(&at).is_some_and(|bd| {
                            !matches!(bd.activation_location(), TwoPhaseActivation::NotTwoPhase)
                        });
                        reference = at_site.get(&(body, at)).and_then(|records| {
                            records.iter().find_map(|&(i, p)| {
                                let loan = match p.fact() {
                                    Fact::Reserve { loan, .. } if reserve => loan,
                                    Fact::Borrow { loan, .. } if !reserve => loan,
                                    _ => return None,
                                };
                                if loan.issue != format!("{at:?}")
                                    || loan.index != key
                                    || loan.source.id != source
                                {
                                    return None;
                                }
                                if let Some(q) = loan.receiver.as_ref() {
                                    if q.id != *dst {
                                        return None;
                                    }
                                }
                                Some(i)
                            })
                        });
                        out.push(json!({"body":body,"at":xy(at),"role":if reserve{"Reservation"}else{"Borrow"},
                        "loan":key,"place":source,"proof":reference}));
                    }
                }
            }
            let proof=reference.or_else(||at_site.get(&(body,at)).and_then(|records|records.iter().find_map(|&(i,p)|{
                let block=&mir[at.block];
                if let Some(to)=edge {
                    if !matches!(p.domain().witness,MarkWitness::Edge(a,b) if a==at && b==*to)
                        || !matches!(block.terminator().kind,TerminatorKind::Call{destination,target:Some(next),..}
                           if at==mir.terminator_loc(at.block) && next.start_location()==*to &&
                              PlaceId::new(tcx,destination)==*dst) { return None }
                    if let Fact::Result{dest,via:ResultPath::EarlyReturn{branch,residual,input,..},..}=p.fact(){
                        let TerminatorKind::Call{ref func,..}=block.terminator().kind else{return None};
                        let TerminatorKind::Call{func:ref producer,ref args,destination,..}=mir[branch.block].terminator().kind else{return None};
                        let [arg]=args.as_ref() else{return None};
                        return (dest.id==*dst && dst.local==rustc_middle::mir::RETURN_PLACE
                            && p.route().last()==Some(&at) && p.route().first()==Some(branch)
                            && destination.as_local()==Some(residual.local)
                            && PlaceId::new(tcx,arg.node.place()?)==*input
                            && tcx.is_lang_item(producer.const_fn_def()?.0,rustc_hir::LangItem::TryTraitBranch)
                            && tcx.is_lang_item(func.const_fn_def()?.0,rustc_hir::LangItem::TryTraitFromResidual)).then_some(i)
                    }
                    return matches!(p.fact(),Fact::Result{dest,via:ResultPath::Whole,..} if dest.id==*dst).then_some(i)
                }
                let StatementKind::Assign(actual)=&block.statements.get(at.statement_index)?.kind else{return None};
                if PlaceId::new(tcx,actual.0)!=*dst{return None}
                let target=match p.fact(){
                    Fact::GuardView{slot,..}|Fact::Borrow{usage:Some(BorrowUse::Guard{slot,..}),..} if slot==dst=>return Some(i),
                    Fact::Store{dest,..}|Fact::WriteThrough{dest,..}|Fact::StaticCopy{dest,..}|
                    Fact::Constant{dest,..}|Fact::Borrow{to:Some(Destination::Place(dest)),..}|
                    Fact::Move{to:Destination::Place(dest),..}|Fact::Copy{to:Destination::Place(dest),..}=>dest,
                    _=>return None,
                };
                (target.id==*dst).then_some(i)
            })));
            out.push(json!({"body":body,"at":xy(at),"role":if edge.is_some(){"CallResult"}else{"Assignment"},
                "place":dst,"successor":edge.map(xy),"proof":proof}));
        }
    }
    Value::Array(out)
}
