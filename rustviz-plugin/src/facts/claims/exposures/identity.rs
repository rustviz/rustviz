//! A must proof, independent of regions. Certificates for a reference
//! local apply to every initialized read of that local. To get that
//! property we require a single definition, outside any cycle, with no
//! writable address. Intermediate fields are resolved at the copy site.
use rustc_middle::{
    mir::*,
    ty::{self, TyCtxt},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Identity {
    // A distinct root, installed by the ABI rather than a Ref rvalue.
    pub(crate) inputs: BTreeSet<Local>,
    pub(crate) origins: BTreeMap<Local, BTreeSet<Location>>,
    pub(crate) reads: BTreeMap<(Local, Vec<usize>, Location), BTreeSet<Location>>,
    pub(crate) calls: BTreeMap<Local, String>,
    pub(crate) indexed: BTreeSet<Local>,
    pub(crate) cycles: BTreeSet<BasicBlock>,
    pub(crate) blocked: BTreeSet<Local>,
}

// Kosaraju's second pass. A syntactically unique store in a nontrivial
// component (or a self-loop) can install a different value on each visit.
fn cyclic(b: &Body<'_>) -> BTreeSet<BasicBlock> {
    let mut seen = BTreeSet::new();
    let mut cycles = BTreeSet::new();
    for &root in b.basic_blocks.reverse_postorder() {
        if !seen.insert(root) {
            continue;
        }
        let mut todo = vec![root];
        while let Some(bb) = todo.pop() {
            for &pred in crate::facts::graph::incoming(b, bb) {
                if b.basic_blocks.dominators().is_reachable(pred) && seen.insert(pred) {
                    todo.push(pred);
                    cycles.extend([root, pred]);
                } else if pred == bb {
                    cycles.insert(bb);
                }
            }
        }
    }
    cycles
}

struct Definitions<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    aliases: &'a super::Exposures,
    writes: BTreeMap<Local, Vec<(Location, Place<'tcx>)>>,
    blocked: BTreeSet<Local>,
    cycles: BTreeSet<BasicBlock>,
}

impl<'a, 'tcx> Definitions<'a, 'tcx> {
    fn fields(&self, p: Place<'tcx>) -> Option<Vec<usize>> {
        p.iter_projections()
            .map(|(base, elem)| {
                let ProjectionElem::Field(field, _) = elem else {
                    return None;
                };
                match base.ty(self.body, self.tcx).ty.kind() {
                    ty::Tuple(_) => Some(field.index()),
                    ty::Adt(d, _) if d.is_struct() && d.did().is_local() => Some(field.index()),
                    _ => None,
                }
            })
            .collect()
    }

    fn trace(
        &self,
        mut local: Local,
        mut path: Vec<usize>,
        mut before: Option<Location>,
    ) -> BTreeSet<Location> {
        let mut issues = BTreeSet::new();
        let doms = self.body.basic_blocks.dominators();
        // A chain strictly descends in dominance. Bound work even for
        // generated deep tuple nests. A missing suffix proves no ancestor.
        for _ in 0..64 {
            // An address taken strictly after a snapshot cannot affect
            // it, unless the read itself can run again.
            if local.index() <= self.body.arg_count
                || self.blocked.contains(&local)
                || self.aliases.at.get(&local).is_some_and(|sites| {
                    sites.iter().any(|&site| {
                        !before.is_some_and(|read| {
                            read != site
                                && read.dominates(site, doms)
                                && !self.cycles.contains(&read.block)
                        })
                    })
                })
            {
                break;
            }
            let Some(writes) = self.writes.get(&local) else {
                break;
            };
            let mut chosen: Option<(Location, usize)> = None;
            for &(at, dst) in writes {
                let Some(field) = self.fields(dst) else {
                    return issues;
                };
                if !path.starts_with(&field) && !field.starts_with(&path) {
                    continue;
                }
                // A later overwrite cannot change an earlier snapshot.
                if before.is_some_and(|end: Location| end != at && end.dominates(at, doms))
                    && !self.cycles.contains(&at.block)
                {
                    continue;
                }
                if self.cycles.contains(&at.block)
                    || !path.starts_with(&field)
                    || before.is_some_and(|end| at == end || !at.dominates(end, doms))
                {
                    return issues;
                }
                if let Some((prev, _)) = chosen {
                    // The final slot must have exactly one definition.
                    // A projected input may have a later, dominating store.
                    if before.is_none() {
                        return issues;
                    }
                    if at.dominates(prev, doms) {
                        continue;
                    }
                    if !prev.dominates(at, doms) {
                        return issues;
                    }
                }
                chosen = Some((at, field.len()));
            }
            let Some((at, prefix)) = chosen else { break };
            path.drain(..prefix);
            before = Some(at);
            let bb = &self.body[at.block];
            let input = if let Some(s) = bb.statements.get(at.statement_index) {
                let StatementKind::Assign(a) = &s.kind else {
                    break;
                };
                match &a.1 {
                    Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, p)
                        if path.is_empty() =>
                    {
                        if self.body.local_decls[p.local].ty.is_raw_ptr()
                            || p.iter_projections().any(|(base, step)| {
                                matches!(step, ProjectionElem::Deref)
                                    && !base.ty(self.body, self.tcx).ty.is_ref()
                            })
                            || p.projection.iter().any(|e| {
                                !matches!(
                                    e,
                                    ProjectionElem::Deref
                                        | ProjectionElem::Field(..)
                                        | ProjectionElem::Downcast(..)
                                )
                            })
                        {
                            break;
                        }
                        // This Ref proves its own issue. Only a reborrow
                        // through a reference can carry an older issue.
                        issues.insert(at);
                        if !self.body.local_decls[p.local].ty.is_ref()
                            || !matches!(p.projection.first(), Some(ProjectionElem::Deref))
                            || !p.projection[1..].iter().all(|e| {
                                matches!(
                                    e,
                                    ProjectionElem::Field(..) | ProjectionElem::Downcast(..)
                                )
                            })
                        {
                            break;
                        }
                        local = p.local;
                        continue;
                    }
                    Rvalue::Use(op) => op.place(),
                    Rvalue::Aggregate(kind, ops)
                        if !path.is_empty()
                            && (matches!(**kind, AggregateKind::Tuple)
                                || matches!(**kind, AggregateKind::Adt(id,..) if id.is_local() && self.tcx.adt_def(id).is_struct())) =>
                    {
                        ops.iter().nth(path.remove(0)).and_then(Operand::place)
                    }
                    _ => None,
                }
            } else {
                // Only the standard String -> str shared deref. Never
                // authorize a user Deref impl, Index or a general call.
                let TerminatorKind::Call {
                    func,
                    args,
                    target: Some(_),
                    ..
                } = &bb.terminator().kind
                else {
                    break;
                };
                let Some((id, generics)) = func.const_fn_def() else {
                    break;
                };
                let [arg] = &**args else { break };
                if !path.is_empty()
                    || !self
                        .tcx
                        .is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id)
                        && (!self
                            .tcx
                            .trait_of_assoc(id)
                            .is_some_and(|d| Some(d) == self.tcx.lang_items().deref_trait())
                            || !generics
                                .type_at(0)
                                .ty_adt_def()
                                .is_some_and(|d| Some(d.did()) == self.tcx.lang_items().string()))
                {
                    break;
                }
                arg.node.place()
            };
            let Some(p) = input else { break };
            let Some(mut fields) = self.fields(p) else {
                break;
            };
            fields.append(&mut path);
            path = fields;
            local = p.local;
        }
        issues
    }
}

// At a specific use we can also certify a reassigned local or a
// projected reference slot, using the dominating definition at that use.
impl<'tcx> visit::Visitor<'tcx> for Reads<'_, '_, 'tcx> {
    fn visit_place(&mut self, p: &Place<'tcx>, cx: visit::PlaceContext, at: Location) {
        if !cx.is_use() || cx.is_place_assignment() && !p.is_indirect() {
            return;
        }
        let mut path = Vec::new();
        let mut ty = self.defs.body.local_decls[p.local].ty;
        for elem in p.projection {
            let ProjectionElem::Field(field, t) = elem else {
                break;
            };
            if !matches!(ty.kind(), ty::Tuple(_))
                && !ty
                    .ty_adt_def()
                    .is_some_and(|d| d.is_struct() && d.did().is_local())
            {
                return;
            }
            path.push(field.index());
            ty = t;
        }
        if ty.is_ref()
            && !self
                .out
                .origins
                .get(&p.local)
                .is_some_and(|s| !s.is_empty())
        {
            let issues = self.defs.trace(p.local, path.clone(), Some(at));
            if !issues.is_empty() {
                self.out.reads.insert((p.local, path, at), issues);
            }
        }
    }
}
struct Reads<'a, 'b, 'tcx> {
    defs: &'a Definitions<'b, 'tcx>,
    out: &'a mut Identity,
}

impl Identity {
    // (The tests' own MIR reader compiles this file by itself, without the crate.)
    #[expect(clippy::disallowed_methods, reason = "no crate::facts::type_parts here")]
    pub(crate) fn collect<'tcx>(
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        aliases: &super::Exposures,
    ) -> Self {
        let mut out = Self::default();
        let mut defs = Definitions {
            tcx,
            body: b,
            writes: BTreeMap::new(),
            aliases,
            blocked: BTreeSet::new(),
            cycles: cyclic(b),
        };
        for &block in b.basic_blocks.reverse_postorder() {
            let bb = &b[block];
            for (statement_index, s) in bb.statements.iter().enumerate() {
                let at = Location {
                    block,
                    statement_index,
                };
                match &s.kind {
                    StatementKind::Assign(a) => {
                        if !a.0.is_indirect() {
                            defs.writes.entry(a.0.local).or_default().push((at, a.0));
                        }
                        if let Rvalue::Use(op) = &a.1 {
                            if op.place().is_some_and(|p| {
                                p.projection.iter().any(|e| {
                                    matches!(
                                        e,
                                        ProjectionElem::Index(_)
                                            | ProjectionElem::ConstantIndex { .. }
                                    )
                                })
                            }) {
                                out.indexed.insert(a.0.local);
                            }
                        }
                        if let Rvalue::Ref(_, BorrowKind::Shared, p) = a.1 {
                            if !p.is_indirect()
                                && !tcx
                                    .erase_and_anonymize_regions(p.ty(b, tcx).ty)
                                    .is_freeze(tcx, b.typing_env(tcx))
                            {
                                defs.blocked.insert(p.local);
                            }
                        }
                    }
                    StatementKind::SetDiscriminant { place, .. } => {
                        defs.blocked.insert(place.local);
                    }
                    _ => (),
                }
            }
            match &bb.terminator().kind {
                TerminatorKind::Call {
                    func, destination, ..
                } if !destination.is_indirect() => {
                    defs.writes
                        .entry(destination.local)
                        .or_default()
                        .push((b.terminator_loc(block), *destination));
                    if let Some((id, _)) = func.const_fn_def() {
                        if let Some(name) = tcx.opt_item_name(id) {
                            out.calls.insert(destination.local, name.to_string());
                        }
                    }
                }
                TerminatorKind::InlineAsm { .. } => return Self::default(),
                _ => (),
            }
        }
        for (local, d) in b.local_decls.iter_enumerated() {
            if !d.ty.is_ref() {
                continue;
            }
            if local.index() > 0 && local.index() <= b.arg_count && !defs.writes.contains_key(&local)
                && !defs.blocked.contains(&local) && !aliases.at.contains_key(&local)
            {
                out.inputs.insert(local);
            }
            if defs.writes.get(&local).is_none_or(|w| w.len() != 1) {
                out.calls.remove(&local);
                out.indexed.remove(&local);
            }
            out.origins
                .insert(local, defs.trace(local, Vec::new(), None));
        }
        visit::Visitor::visit_body(
            &mut Reads {
                defs: &defs,
                out: &mut out,
            },
            b,
        );
        out.cycles = defs.cycles;
        out.blocked = defs.blocked;
        out.blocked.extend(aliases.at.keys().copied());
        out
    }
}
