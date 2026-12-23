//! One inventory of the operations that survived ElaborateDrops.
//! The original Drop is an NLL use. Its destructor, deallocation,
//! flag test and projected destructors need not coincide.
use crate::facts::type_parts::SamePart as _;
use super::*;

#[derive(Debug, Clone)]
struct Operation<'tcx> {
    owner: Place<'tcx>,
    allocation: bool,
    // A switch on an opened enum can dispatch to whole-value
    // glue. In that case the MIR Place has no Downcast.
    guards: Vec<(Place<'tcx>, BTreeSet<u128>)>,
}

/// Tag each original Drop before rustc elaborates its ladder. Original
/// SourceInfo can be shared; child scopes preserve its lint root and
/// distinguish those drops across CFG simplification. Only switches on
/// elaboration-created Booleans count as flag tests. Keep these tests
/// on the drop-elaborated CFG, separate from source-level conditions.
#[derive(Default)]
pub(super) struct Elaboration<'tcx> {
    available: bool,
    pub(super) flags: BTreeMap<Location, Vec<Place<'tcx>>>,
    ops: BTreeMap<Location, Vec<Operation<'tcx>>>,
}
impl<'tcx> Elaboration<'tcx> {
    /// Operations that can affect this place on these incoming
    /// edges. Rustc tracks the flag of each move path separately,
    /// including the inactive payload paths of an open enum drop.
    pub(super) fn affects(
        &self,
        tcx: TyCtxt<'tcx>,
        at: Location,
        p: Place<'tcx>,
        rt: &mut Flow<'_, '_, 'tcx>,
        sites: &[Location],
        after: bool,
    ) -> Option<bool> {
        if !self.available {
            return None;
        }
        Some(self.ops.get(&at).is_some_and(|ops| {
            ops.iter().any(|op| {
                let part = if place_under(op.owner, p) {
                    op.owner
                } else if !op.allocation && place_under(p, op.owner) {
                    p
                } else {
                    return false;
                };
                let path = match rt.md.rev_lookup.find(part.as_ref()) {
                    LookupResult::Exact(m) | LookupResult::Parent(Some(m)) => Some(m),
                    _ => None,
                };
                if path.is_some_and(|m| !rt.state(sites, after, m).may_init) {
                    return false;
                }
                op.guards.iter().all(|(owner, tags)| {
                    sites
                        .iter()
                        .any(|&site| can_select(tcx, rt, site, *owner, tags))
                })
            })
        }))
    }
    // The MIR operation dropping an old Option is a real use even
    // for None. The Some payload, however, cannot run a destructor.
    pub(super) fn empty_option(
        &self,
        tcx: TyCtxt<'tcx>,
        rt: &Flow<'_, '_, 'tcx>,
        at: Location,
        p: Place<'tcx>,
    ) -> bool {
        let Some(def) = p.ty(rt.body, tcx).ty.ty_adt_def() else {
            return false;
        };
        if !tcx.is_lang_item(def.did(), rustc_hir::LangItem::Option) {
            return false;
        }
        let tags = def
            .discriminants(tcx)
            .filter(|(v, _)| !def.variant(*v).fields.is_empty())
            .map(|(_, d)| d.val)
            .collect();
        !can_select(tcx, rt, at, p, &tags)
    }
    pub(super) fn available(&self) -> bool {
        self.available
    }
    pub(super) fn site(&self, at: Location) -> bool {
        self.available && self.ops.contains_key(&at)
    }
    // A retained whole-value Drop also enters its fields' glue.
    // A Box destructor call releases the allocation only. It must
    // never serve as evidence of dropping a pointed-to value.
    pub(super) fn runs(&self, at: Location, p: Place<'tcx>) -> Option<bool> {
        if !self.available {
            return None;
        }
        Some(self.ops.get(&at).is_some_and(|ops| {
            ops.iter()
                .any(|op| place_under(op.owner, p) || !op.allocation && place_under(p, op.owner))
        }))
    }
}

pub(super) fn elaborate<'tcx>(tcx: TyCtxt<'tcx>, original: &Body<'tcx>) -> Elaboration<'tcx> {
    if tcx.is_coroutine(original.source.def_id())
        && original
            .basic_blocks
            .iter()
            .any(|b| matches!(b.terminator().kind, TerminatorKind::Yield { .. }))
    {
        return Elaboration::default();
    }
    let mut body = original.clone();
    let mut owners = BTreeMap::new();
    for (bb, block) in body
        .basic_blocks
        .as_mut_preserves_cfg()
        .iter_enumerated_mut()
    {
        let end = block.terminator_mut();
        if !matches!(end.kind, TerminatorKind::Drop { .. }) {
            continue;
        }
        let parent = end.source_info.scope;
        let mut scope = body.source_scopes[parent].clone();
        scope.parent_scope = Some(parent);
        let scope = body.source_scopes.push(scope);
        end.source_info.scope = scope;
        owners.insert(scope.index(), original.terminator_loc(bb));
    }
    if owners.is_empty() {
        return Elaboration::default();
    }
    rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut body);
    // Open Box drops lower their dereference through a fresh pointer
    // temporary. Resolve it back to the Box projection that supplied it.
    let mut pointers = BTreeMap::new();
    let mut ambiguous = BTreeSet::new();
    for block in body.basic_blocks.iter() {
        for stmt in &block.statements {
            let StatementKind::Assign(a) = &stmt.kind else {
                continue;
            };
            let Some(l) =
                a.0.as_local()
                    .filter(|l| l.index() >= original.local_decls.len())
            else {
                continue;
            };
            let owner = match a.1 {
                Rvalue::Cast(rustc_middle::mir::CastKind::Transmute, Operand::Copy(src), ptr) => {
                    let [prefix @ .., ProjectionElem::Field(a, _), ProjectionElem::Field(b, _)] =
                        &src.projection[..]
                    else {
                        continue;
                    };
                    if a.index() != 0 || b.index() != 0 {
                        continue;
                    }
                    let owner = Place::from(src.local).project_deeper(prefix, tcx);
                    let Some(t) = owner.ty(&body, tcx).ty.boxed_ty() else {
                        continue;
                    };
                    if ptr != rustc_middle::ty::Ty::new_imm_ptr(tcx, t) {
                        continue;
                    }
                    owner
                }
                Rvalue::Use(Operand::Copy(p))
                    if p.is_indirect() || p.ty(&body, tcx).ty.is_box() =>
                {
                    p
                }
                _ => continue,
            };
            if pointers.insert(l, owner).is_some() {
                ambiguous.insert(l);
            }
        }
    }
    let resolve = |mut p: Place<'tcx>| {
        for _ in 0..pointers.len() {
            let Some(owner) = pointers.get(&p.local) else {
                break;
            };
            if ambiguous.contains(&p.local)
                || !matches!(p.projection.first(), Some(ProjectionElem::Deref))
            {
                break;
            }
            p = owner.same_part(p.projection, &body, tcx);
        }
        p
    };
    let mut ops = BTreeMap::<Location, Vec<_>>::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if !body.basic_blocks.dominators().is_reachable(bb) {
            continue;
        }
        let term = data.terminator();
        let Some(&origin) = owners.get(&term.source_info.scope.index()) else {
            continue;
        };
        if original[origin.block].is_cleanup != data.is_cleanup {
            continue;
        }
        let mut op = match term.kind {
            TerminatorKind::Drop { place, .. } => Operation {
                owner: resolve(place),
                allocation: false,
                guards: Vec::new(),
            },
            TerminatorKind::Call { ref args, .. } => {
                let Some(arg) = args.first().and_then(|a| a.node.place()) else {
                    return Elaboration::default();
                };
                let Some(owner) = data.statements.iter().rev().find_map(|s| {
                    let StatementKind::Assign(a) = &s.kind else {
                        return None;
                    };
                    let Rvalue::Ref(_, BorrowKind::Mut { .. }, q) = a.1 else {
                        return None;
                    };
                    (arg == a.0).then_some(q)
                }) else {
                    return Elaboration::default();
                };
                Operation {
                    owner: resolve(owner),
                    allocation: true,
                    guards: Vec::new(),
                }
            }
            _ => continue,
        };
        if op.owner.local.index() >= original.local_decls.len() {
            return Elaboration::default();
        }
        // Walk the dominator chain. A selected successor need
        // not itself dominate the operation (e.g. shared arms),
        // so retain every tag with a path to it inside the ladder.
        let dom = body.basic_blocks.dominators();
        let mut pred = bb;
        while let Some(test) = dom.immediate_dominator(pred) {
            pred = test;
            let block = &body[test];
            if block.terminator().source_info.scope != term.source_info.scope {
                break;
            }
            let Some((p, t)) = discriminant(block) else {
                continue;
            };
            let Some(def) = p.ty(&body, tcx).ty.ty_adt_def() else {
                continue;
            };
            let mut ancestors = BTreeSet::new();
            let mut work = vec![bb];
            while let Some(z) = work.pop() {
                if z != test
                    && body[z].terminator().source_info.scope == term.source_info.scope
                    && ancestors.insert(z)
                {
                    work.extend(crate::facts::graph::incoming(&body, z).iter().copied());
                }
            }
            let allowed = def
                .discriminants(tcx)
                .filter_map(|(_, d)| {
                    ancestors
                        .contains(&t.target_for_value(d.val))
                        .then_some(d.val)
                })
                .collect();
            op.guards.push((resolve(p), allowed));
        }
        ops.entry(origin).or_default().push(op);
    }
    let mut tested = BTreeMap::<_, Vec<_>>::new();
    for block in body.basic_blocks.iter() {
        let end = block.terminator();
        let TerminatorKind::SwitchInt {
            discr: Operand::Copy(flag),
            ref targets,
        } = end.kind
        else {
            continue;
        };
        if !flag.projection.is_empty()
            || flag.local.index() < original.local_decls.len()
            || !body.local_decls[flag.local].ty.is_bool()
        {
            continue;
        }
        let Some(&loc) = owners.get(&end.source_info.scope.index()) else {
            continue;
        };
        if original[loc.block].is_cleanup != block.is_cleanup {
            continue;
        }
        let places = tested.entry(loc).or_default();
        // Only operations on the initialized edge before it rejoins the
        // absent edge are guarded. Later drops of siblings share the tag.
        let mut seen = BTreeSet::new();
        let mut work = vec![targets.target_for_value(0)];
        while let Some(bb) = work.pop() {
            let term = body[bb].terminator();
            if seen.insert(bb) && term.source_info.scope == end.source_info.scope {
                work.extend(
                    crate::facts::graph::View::RuntimeWithUnwind.successors(&body, bb).into_iter()
                        .filter(|b| body[*b].is_cleanup == block.is_cleanup),
                );
            }
        }
        work.push(targets.target_for_value(1));
        while let Some(bb) = work.pop() {
            if !seen.insert(bb) {
                continue;
            }
            let data = &body[bb];
            let term = data.terminator();
            if term.source_info.scope != end.source_info.scope
                || data.is_cleanup != block.is_cleanup
            {
                continue;
            }
            let mut record = |p: Place<'tcx>| {
                let p = resolve(p);
                if !places.contains(&p) {
                    places.push(p);
                }
            };
            if let TerminatorKind::Drop { place, .. } = term.kind {
                record(place);
            }
            for stmt in &data.statements {
                if let StatementKind::Assign(a) = &stmt.kind {
                    match a.1 {
                        Rvalue::Ref(_, _, p) if p.ty(&body.local_decls, tcx).ty.is_box() => {
                            record(p)
                        }
                        Rvalue::Discriminant(p) => record(p),
                        _ => {}
                    }
                }
            }
            work.extend(
                crate::facts::graph::View::RuntimeWithUnwind.successors(&body, bb).into_iter()
                    .filter(|b| body[*b].is_cleanup == block.is_cleanup),
            );
        }
    }
    Elaboration {
        available: true,
        ops,
        flags: tested,
    }
}

fn discriminant<'a, 'tcx>(
    block: &'a rustc_middle::mir::BasicBlockData<'tcx>,
) -> Option<(Place<'tcx>, &'a rustc_middle::mir::SwitchTargets)> {
    let TerminatorKind::SwitchInt {
        ref discr,
        ref targets,
    } = block.terminator().kind
    else {
        return None;
    };
    let test = discr.place()?;
    for s in block.statements.iter().rev() {
        if let StatementKind::Assign(a) = &s.kind {
            if a.0 != test {
                continue;
            }
            let Rvalue::Discriminant(q) = a.1 else {
                return None;
            };
            return Some((q, targets));
        }
    }
    None
}

/// Backwards slice of a discriminant test. A whole move invalidates
/// the tag, a payload move preserves it. A constructor defines it.
/// At loops solve the product of location and candidate tag to closure.
fn can_select<'tcx>(
    tcx: TyCtxt<'tcx>,
    rt: &Flow<'_, '_, 'tcx>,
    site: Location,
    p: Place<'tcx>,
    tags: &BTreeSet<u128>,
) -> bool {
    let b = rt.body;
    let Some(def) = p.ty(b, tcx).ty.ty_adt_def() else {
        return true;
    };
    if b.basic_blocks.iter().flat_map(|d| &d.statements).any(|s| {
        matches!(&s.kind,StatementKind::Assign(a) if matches!(a.1,
        Rvalue::Ref(_,BorrowKind::Mut{..},q)|Rvalue::RawPtr(_,q) if place_under(p,q)))
    }) {
        return true;
    }
    let mut work = tags.iter().map(|&t| (site, t)).collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    'site: while let Some((at, tag)) = work.pop() {
        if !seen.insert((at, tag)) {
            continue;
        }
        for (i, s) in b[at.block].statements[..at.statement_index]
            .iter()
            .enumerate()
            .rev()
        {
            match &s.kind {
                StatementKind::Assign(a) if place_under(p, a.0) => {
                    if a.0 == p {
                        if assigned_none(
                            tcx,
                            b,
                            Location {
                                statement_index: i,
                                ..at
                            },
                            p,
                            &a.1,
                        ) {
                            if def.discriminants(tcx).any(|(v, t)| {
                                t.val == tag
                                    && tcx.is_lang_item(
                                        def.variant(v).def_id,
                                        rustc_hir::LangItem::OptionNone,
                                    )
                            }) {
                                return true;
                            }
                            continue 'site;
                        }
                        if let Rvalue::Aggregate(k, _) = &a.1 {
                            if let AggregateKind::Adt(_, v, ..) = **k {
                                if def.discriminant_for_variant(tcx, v).val == tag {
                                    return true;
                                }
                                continue 'site;
                            }
                        }
                    }
                    return true;
                }
                StatementKind::SetDiscriminant {
                    place,
                    variant_index,
                } if **place == p => {
                    if def.discriminant_for_variant(tcx, *variant_index).val == tag {
                        return true;
                    }
                    continue 'site;
                }
                _ => {}
            }
            if rt.md.loc_map[Location {
                statement_index: i,
                ..at
            }]
            .iter()
            .any(|&m| place_under(p, rt.md.move_paths[rt.md.moves[m].path].place))
            {
                continue 'site;
            }
        }
        if at.block == rustc_middle::mir::START_BLOCK {
            return true;
        }
        for &pred in crate::facts::graph::incoming(b, at.block) {
            let block = &b[pred];
            if let Some((q, t)) = discriminant(block) {
                if q == p && t.target_for_value(tag) != at.block {
                    continue;
                }
            }
            if matches!(block.terminator().kind,TerminatorKind::Call{destination,target,..}
                if target==Some(at.block)&&place_under(p,destination))
            {
                return true;
            }
            work.push((b.terminator_loc(pred), tag));
        }
    }
    false
}
