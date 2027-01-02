//! Check the instantiated signature against constraints at each call.
use super::{bad, position, Check, Origin, PoloniusInput, Walk};
use crate::steps::history::{Action::*, *};
use rustc_middle::{
    mir::{self, Local, Operand},
    ty::{self, TyCtxt},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum Actual {
    Local(usize),
    Literal(usize),
}

#[derive(Debug, Serialize)]
pub(in crate::steps) struct Formal {
    pub(in crate::steps) call: Id,
    pub(in crate::steps) argument: usize,
    // Retain the span on this particular MIR operand. Its type
    // or its region cannot distinguish f(p, p)'s two occurrences.
    #[serde(skip)]
    pub(in crate::steps) span: rustc_span::Span,
    pub(in crate::steps) at: [usize; 2],
    #[serde(flatten)]
    from: Actual,
    pub(in crate::steps) region: usize,
}

impl Formal {
    pub(in crate::steps) fn local(&self) -> Option<usize> {
        match self.from {
            Actual::Local(x) => Some(x),
            Actual::Literal(_) => None,
        }
    }
}

// Incidence at a single call, before taking any transitive closure.
// An SCC or two equal region solutions would lose both the position
// and the instruction which imposed the requirement.
type Arcs = BTreeMap<usize, BTreeSet<(usize, usize)>>;

#[derive(Default)]
struct Requirements {
    here: Vec<[usize; 2]>,
    everywhere: Vec<[usize; 2]>,
}

#[derive(Default)]
pub(super) struct Edges {
    points: usize,
    outgoing: Arcs,
    incoming: Arcs,
    reserved: BTreeSet<usize>,
}

impl Edges {
    pub(super) fn new(raw: &PoloniusInput, points: usize) -> Self {
        let mut edges = Self {
            points,
            ..Self::default()
        };
        edges
            .reserved
            .extend(raw.universal_region.iter().map(|r| r.as_usize()));
        edges.reserved.extend(
            raw.use_of_var_derefs_origin
                .iter()
                .map(|(_, r)| r.as_usize()),
        );
        for &(a, b, p) in &raw.subset_base {
            let (a, b, p) = (a.as_usize(), b.as_usize(), p.as_usize());
            edges.outgoing.entry(a).or_default().insert((b, p));
            edges.incoming.entry(b).or_default().insert((a, p));
        }
        edges
    }

    pub(super) fn contains(&self, from: usize, to: usize, point: usize) -> bool {
        self.outgoing
            .get(&from)
            .is_some_and(|es| es.contains(&(to, point)))
    }

    /// A private shared input to a consumer that returns no
    /// lifetimes. With &T as T, rustc also instantiates the inner
    /// region and requires it to outlive this borrow.
    pub(super) fn consumer(&mut self, regions: &[usize], mid: usize, i: usize) -> Check<usize> {
        let (&address, inside) = regions.split_first().ok_or(bad(i, "format operand"))?;
        let formal = self
            .target(address, mid, i)
            .map_err(|_| bad(i, "format formal"))?;
        let mut private = BTreeSet::from([formal]);
        let mut needed = Requirements::default();
        needed.here.push([address, formal]);
        for &input in inside {
            let actual = self.target(input, mid, i)?;
            if !private.insert(actual) {
                return Err(bad(i, "shared argument region"));
            }
            needed.here.extend([[input, actual], [actual, formal]]);
        }
        self.verify(&needed, &private, mid, i)?;
        Ok(formal)
    }

    /// A String dereference instantiates one fresh lifetime for
    /// both its receiver and its result. Attribute both edges to
    /// this instruction, including the one to the actual result.
    pub(super) fn conversion(
        &mut self,
        input: usize,
        output: usize,
        mid: usize,
        i: usize,
    ) -> Check<Vec<usize>> {
        let formal = self.target(input, mid, i)?;
        self.verify(
            &Requirements {
                here: vec![[input, formal], [formal, output]],
                ..Default::default()
            },
            &BTreeSet::from([formal]),
            mid,
            i,
        )?;
        Ok(vec![input, formal, output])
    }

    // The operand has a fresh slot. Even in k(p, p), each saved
    // operand has exactly one outgoing constraint at this terminator.
    fn target(&self, actual: usize, mid: usize, i: usize) -> Check<usize> {
        let edges = self.outgoing.get(&actual).ok_or(bad(i, "formal region"))?;
        let &(formal, at) = edges.first().ok_or(bad(i, "formal region"))?;
        if at != mid || edges.len() != 1 {
            return Err(bad(i, "call constraint"));
        }
        Ok(formal)
    }
}

impl Edges {
    // On a qualified path rustc can keep an independent type for the
    // path and a separately instantiated set of written placeholders.
    // Relate the former to the callee at the call, the latter to the
    // path at *every* point. The predicates then apply to the latter.
    fn requirements<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &mir::Body<'tcx>,
        f: &mir::ConstOperand<'tcx>,
        instance: &mut super::instance::Instance,
        i: usize,
    ) -> Check<Requirements> {
        let mut needed = Requirements::default();
        let Some(index) = f.user_ty.filter(|_| !instance.early.is_empty()) else {
            needed.here = instance.outlives.clone();
            return Ok(needed);
        };
        let bad_path = || bad(i, "qualified lifetime arguments");
        let a = b.user_type_annotations.get(index).ok_or_else(bad_path)?;
        let (ty::FnDef(def, _), ty::FnDef(item, args), ty::UserTypeKind::TypeOf(written, user)) = (
            *f.const_.ty().kind(),
            *a.inferred_ty.kind(),
            a.user_ty.value.kind,
        ) else {
            return Err(bad_path());
        };
        let owner = user.user_self_ty.ok_or_else(bad_path)?;
        // The path can name an associated type that normalizes to
        // the impl type. Check that normalizing a closed qualifier
        // has no lifetime to erase and introduces no substitution.
        use ty::TypeVisitableExt;
        let qualifier = owner.self_ty;
        if !qualifier.is_global()
            || qualifier.has_bound_vars()
            || qualifier.has_free_regions()
            || qualifier.has_type_flags(ty::TypeFlags::HAS_CANONICAL_BOUND)
        {
            return Err(bad_path());
        }
        let actual = tcx
            .try_normalize_erasing_regions(
                ty::TypingEnv::post_analysis(tcx, b.source.def_id()),
                ty::Unnormalized::new_wip(qualifier),
            )
            .map_err(|_| bad_path())?;
        if item != def
            || written != def
            || tcx.inherent_impl_of_assoc(def) != Some(owner.impl_def_id)
            || tcx
                .type_of(owner.impl_def_id)
                .instantiate_identity()
                .skip_norm_wip()
                != actual
            || args.len() != instance.early.len()
            || args.len() != user.args.len()
        {
            return Err(bad_path());
        }
        let mut names = BTreeMap::from([(0, 0)]); // static is unchanged
        for (j, &actual) in instance.early.iter().enumerate() {
            if !matches!(user.args[j].as_region().map(|r|r.kind()),
                Some(ty::ReBound(ty::BoundVarIndexKind::Canonical,r)) if r.var.as_usize()==j)
            {
                return Err(bad_path());
            }
            let ty::ReVar(vid) = args[j].as_region().ok_or_else(bad_path)?.kind() else {
                return Err(bad_path());
            };
            let inferred = vid.as_usize();
            // Point zero is Start at entry. Only the all-points
            // equality can leave the inferred region there.
            let mut all = self
                .outgoing
                .get(&inferred)
                .ok_or_else(bad_path)?
                .iter()
                .filter_map(|&(to, p)| (p == 0).then_some(to));
            let placeholder = all.next().ok_or_else(bad_path)?;
            if all.next().is_some()
                || !instance.private.insert(inferred)
                || !instance.private.insert(placeholder)
            {
                return Err(bad_path());
            }
            needed.here.extend([[actual, inferred], [inferred, actual]]);
            needed
                .everywhere
                .extend([[inferred, placeholder], [placeholder, inferred]]);
            names.insert(actual, placeholder);
            instance.annotation.push([inferred, placeholder]);
        }
        for &[a, b] in &instance.outlives {
            // The annotation proves predicates with the actual
            // 'static. make_subregion discards 'static: 'a there.
            // A bound in the opposite direction is still required.
            if a == 0 {
                continue;
            }
            needed.everywhere.push([
                *names.get(&a).ok_or_else(bad_path)?,
                *names.get(&b).ok_or_else(bad_path)?,
            ]);
        }
        Ok(needed)
    }

    // Check every edge at the terminator. A private region may have
    // exactly these incident edges, even if it is used only in bounds.
    // 'static is shared, so check the required edges there individually.
    fn verify(
        &mut self,
        needed: &Requirements,
        private: &BTreeSet<usize>,
        mid: usize,
        i: usize,
    ) -> Check<()> {
        let mut incoming = Arcs::new();
        let mut outgoing = Arcs::new();
        let singles = needed.here.iter().map(|&pair| (pair, mid));
        let uniform = needed
            .everywhere
            .iter()
            .flat_map(|&pair| (0..self.points).map(move |point| (pair, point)));
        for ([a, b], point) in singles.chain(uniform) {
            if !self.contains(a, b, point) {
                return Err(bad(i, "missing call constraint"));
            }
            incoming.entry(b).or_default().insert((a, point));
            outgoing.entry(a).or_default().insert((b, point));
        }
        for v in private {
            if !self.reserved.insert(*v)
                || self.incoming.get(v) != incoming.get(v)
                || self.outgoing.get(v) != outgoing.get(v)
            {
                return Err(bad(i, "shared call instance"));
            }
        }
        Ok(())
    }

    // Use actual incidence, before SCC condensation. Do not cross to
    // other calls through a 'static assumption or a local carrier.
    fn suppliers(&self, private: &BTreeSet<usize>, root: usize, mid: usize) -> BTreeSet<usize> {
        let mut need = BTreeSet::new();
        let mut pending = vec![root];
        while let Some(v) = pending.pop() {
            if need.insert(v) {
                for &(src, at) in self.incoming.get(&v).into_iter().flatten() {
                    if at == mid && private.contains(&src) {
                        pending.push(src);
                    }
                }
            }
        }
        need
    }
}

// Actual loans carried by the selected MIR operands, including
// loans retained through a reborrow and private adjustments.
pub(super) struct Delivery {
    pub dest: Local,
    pub call: Id,
    pub output: usize,
    pub trail: Vec<usize>,
}

impl<'tcx> Walk<'_, 'tcx> {
    // Every reference input contributes a demand at this terminator.
    // The actual carrier and the checked call constraint are independent
    // reasons for the same loan bits. A literal has no local to prolong.
    pub(super) fn formal_seeds(
        &self,
        tcx: TyCtxt<'tcx>,
        h: &History,
    ) -> Check<BTreeMap<usize, Vec<Local>>> {
        let b = &self.facts.body;
        let graph = self.facts.region_inference_context.constraint_sccs();
        let mut actual = self.evidence.formals.iter();
        let mut seeds = BTreeMap::<usize, Vec<Local>>::new();
        for (i, &loc) in self.path.iter().enumerate() {
            let Some(call) = self
                .events(i)
                .find(|&j| matches!(h.events[j].action, Call { format: None, .. }))
            else {
                continue;
            };
            let block = &b[loc.block];
            let mir::TerminatorKind::Call { func, args, .. } = &block.terminator().kind else {
                return Err(bad(i, "missing call"));
            };
            let ty::FnDef(id, params) = *func.ty(&b.local_decls, tcx).kind() else {
                return Err(bad(i, "missing signature"));
            };
            if !id.is_local()
                && !self.events(i).any(|j| {
                    matches!(h.events[j].action,
                Complete { call: k } if k == call)
                })
            {
                continue; // e.g. String::from with a literal
            }
            let binder = tcx.fn_sig(id).instantiate(tcx, params).skip_norm_wip();
            let shape = tcx.instantiate_bound_regions_with_erased(binder);
            let sig = binder.skip_binder();
            if sig.inputs().len() != args.len() || loc.statement_index != block.statements.len() {
                return Err(bad(i, "wrong signature"));
            }
            for (k, (&t, arg)) in sig.inputs().iter().zip(args).enumerate() {
                let ty::Ref(r, _, _) = *t.kind() else {
                    continue;
                };
                let f = actual.next().ok_or(bad(i, "missing formal demand"))?;
                if f.call != call
                    || f.at != position(loc)
                    || f.argument != k
                    || f.span != arg.span
                    || tcx.erase_and_anonymize_regions(arg.node.ty(&b.local_decls, tcx))
                        != tcx.erase_and_anonymize_regions(shape.inputs()[k])
                {
                    return Err(bad(i, "wrong formal demand"));
                }
                let input = match (&arg.node, &f.from) {
                    (Operand::Constant(c), Actual::Literal(v)) if super::literal(c, i)? == *v => *v,
                    (Operand::Move(p) | Operand::Copy(p), Actual::Local(n))
                        if p.as_local().is_some() && p.local.index() == *n =>
                    {
                        let c = self
                            .carriers
                            .at(p.local, i)
                            .filter(|c| c.live(i))
                            .ok_or(bad(i, "formal argument"))?;
                        seeds.entry(i).or_default().push(p.local);
                        c.region
                    }
                    _ => return Err(bad(i, "formal supplier")),
                };
                let component = |r| {
                    graph
                        .scc_indices()
                        .get(ty::RegionVid::from_usize(r))
                        .copied()
                        .ok_or(bad(i, "unknown input lifetime"))
                };
                let from = component(input)?;
                let to = component(f.region)?;
                if from != to && !graph.successors(from).contains(&to) {
                    return Err(bad(i, "missing formal edge"));
                }
                // A late input without an output edge is terminal.
                // A result or a declared bound can continue the path
                // through the instance checked at this precise point.
                if matches!(r.kind(), ty::ReBound(..))
                    && !sig.output().is_ref()
                    && (from == to || !graph.successors(to).is_empty())
                {
                    return Err(bad(i, "nonterminal input lifetime"));
                }
            }
        }
        if actual.next().is_some() {
            return Err(bad(0, "extra formal demand"));
        }
        Ok(seeds)
    }

    // Consume the saved operands before installing any result on
    // success. The caller never consults a callee's body.
    pub(super) fn call(
        &mut self,
        tcx: TyCtxt<'tcx>,
        h: &mut History,
        edges: &mut Edges,
        i: usize,
        mid: usize,
    ) -> Check<Option<Delivery>> {
        let b = &self.facts.body;
        let loc = self.path[i];
        let mir::TerminatorKind::Call {
            func: Operand::Constant(func),
            args,
            call_source,
            destination,
            ..
        } = &b[loc.block].terminator().kind
        else {
            return Ok(None);
        };
        let Some(call) = self
            .events(i)
            .find(|&k| matches!(h.events[k].action, Call { format: None, .. }))
        else {
            return Ok(None);
        };
        let Call {
            args: inputs,
            requires,
            result,
            ..
        } = &h.events[call].action
        else {
            unreachable!()
        };
        let end = self
            .events(i)
            .find(|&k| matches!(h.events[k].action, Complete { call: j } if j == call));
        let ty::FnDef(def, params) = *func.const_.ty().kind() else {
            return Err(bad(i, "direct call"));
        };
        if !def.is_local() && end.is_none() && !result.is_reference() {
            return Ok(None); // includes String::from with a direct literal
        }
        // The page lists each written endpoint as a separate operand.
        // Only the first actual can carry a reference in that case.
        let expected = match &args[..] {
            [_, key]
                if matches!(call_source, mir::CallSource::OverloadedOperator)
                    && tcx.trait_of_assoc(def) == tcx.lang_items().index_trait() =>
            {
                1 + crate::steps::lowered::indexing::bounds(tcx, key.node.ty(&b.local_decls, tcx))
                    .unwrap_or(1)
            }
            _ => args.len(),
        };
        if end.is_some_and(|k| k + 1 != call) || inputs.len() != expected {
            return Err(bad(i, "return edge"));
        }
        let sig = tcx
            .fn_sig(def)
            .instantiate(tcx, params)
            .skip_norm_wip()
            .skip_binder();
        if end.is_some()
            != args.iter().any(|a| {
                a.node
                    .ty(&b.local_decls, tcx)
                    .walk()
                    .any(|p| p.as_region().is_some())
            })
        {
            return Err(bad(i, "reference arguments"));
        }
        if args.len() != sig.inputs().len() {
            return Err(bad(i, "argument count"));
        }
        let mut instance = super::instance::Instance::new(tcx, def, params, i)?;
        let mut required = edges.requirements(tcx, b, func, &mut instance, i)?;
        let mut actuals = vec![];
        for (argument, arg) in args.iter().enumerate() {
            let formal = sig.inputs()[argument];
            if !formal.is_ref() {
                continue;
            }
            let entry = inputs
                .get(argument)
                .ok_or(bad(i, "missing reference argument"))?;
            let input = entry.address(&h.events);
            // A literal can occupy the operand directly. It has its
            // own region, but no variable access and no owner.
            let (actual, origin, from, carrier) = match &arg.node {
                Operand::Constant(c) => {
                    let v = super::literal(c, i)?;
                    if *input != Input::Constant || !instance.private.insert(v) {
                        return Err(bad(i, "literal operand"));
                    }
                    (v, Some(Origin::Literal), Actual::Literal(v), None)
                }
                Operand::Move(p) | Operand::Copy(p) => {
                    let c = self
                        .carriers
                        .at(p.local, i)
                        .ok_or(bad(i, "argument carrier"))?;
                    if !p.projection.is_empty()
                        || self.outline.named(p.local).is_some()
                        || c.last != Some(i)
                    {
                        return Err(bad(i, "argument lifetime"));
                    }
                    if matches!(
                        b.local_decls[p.local].ty.kind(),
                        ty::Ref(_, _, mir::Mutability::Mut)
                    ) && c.origin.is_some()
                    {
                        if let Some(root) = c.root {
                            self.writes.entry(call).or_default().push(root);
                        } else if !matches!(c.origin,Some(Origin::Issue(k)) if matches!(h.events[k].action,Lend{..})
                                    && c.operand==Some(k) && input==&Input::From(k))
                            && !matches!(c.origin, Some(Origin::Result(k)) if c.operand==Some(k) && input==&Input::From(k))
                        {
                            return Err(bad(i, "unnamed mutable argument"));
                        }
                        // A result passed straight on has no named
                        // contents. Its arguments are still required.
                    }
                    (
                        c.region,
                        c.origin,
                        Actual::Local(p.local.index()),
                        Some((p.local, c)),
                    )
                }
                _ => return Err(bad(i, "argument operand")),
            };
            let region = edges.target(actual, mid, i)?;
            // A type argument on a method can already identify
            // the inner lifetime. A nested late binder on a local
            // function instead instantiates a fresh formal per
            // position, with an edge from the operand at this call.
            if let ty::Ref(r, inside, mode) = *formal.kind() {
                if matches!(r.kind(), ty::ReBound(..)) {
                    let ty::Ref(_, given, _) = *arg.node.ty(&b.local_decls, tcx).kind() else {
                        return Err(bad(i, "missing address"));
                    };
                    let mut supplied = given.walk().filter_map(|a| a.as_region());
                    for lifetime in inside.walk().filter_map(|a| a.as_region()) {
                        let actual = supplied.next().ok_or(bad(i, "missing inner region"))?;
                        let source = super::instance::item_region(actual, i)?;
                        let inner = if matches!(lifetime.kind(), ty::ReBound(..)) {
                            let mut targets = edges
                                .outgoing
                                .get(&source)
                                .into_iter()
                                .flatten()
                                .filter_map(|&(v, p)| (p == mid).then_some(v));
                            let target =
                                targets.next().ok_or(bad(i, "missing inner constraint"))?;
                            if targets.next().is_some() {
                                return Err(bad(i, "ambiguous inner constraint"));
                            }
                            instance.bind_region(lifetime, target, i)?;
                            required.here.push([source, target]);
                            if mode.is_mut() {
                                required.here.push([target, source]);
                            }
                            target
                        } else {
                            super::instance::item_region(lifetime, i)?
                        };
                        if inner != region {
                            required.here.push([inner, region]);
                        }
                    }
                    if supplied.next().is_some() {
                        return Err(bad(i, "extra inner region"));
                    }
                }
            }
            instance.bind(formal, region, i)?;
            required.here.push([actual, region]);
            actuals.push((argument, region, origin, carrier.map(|(local, _)| local)));
            self.evidence.formals.push(Formal {
                call,
                span: arg.span,
                argument,
                at: position(loc),
                from,
                region,
            });
            if *input == Input::Constant && origin == Some(Origin::Literal) {
                continue;
            }
            let (local, c) = carrier.ok_or(bad(i, "expected argument carrier"))?;
            // A private pointer slot has its own shared issue.
            // The visible input is the value stored in the slot.
            let base = self
                .temporaries
                .addresses
                .locals
                .get(&local)
                .copied()
                .flatten();
            let c = if let Some(slot) = base.filter(|l| self.outline.named(*l).is_none()) {
                let w = self
                    .evidence
                    .pointer_slots
                    .get(&slot.index())
                    .ok_or(bad(i, "missing outer address"))?;
                let pointer = self
                    .carriers
                    .first(slot)
                    .ok_or(bad(i, "missing private pointer"))?;
                let start = pointer.last.ok_or(bad(i, "unused private pointer"))?;
                if c.trail.as_slice() != [w.index]
                    || position(self.path[start]) != w.reserve
                    || c.origin.is_some()
                    || pointer.operand != c.operand
                    || c.first <= start
                {
                    return Err(bad(i, "different saved pointer"));
                }
                if let Input::From(operand) = *input {
                    self.last_operand.record(call, operand, &pointer.trail);
                    self.packed
                        .extend(pointer.trail.iter().map(|&index| super::format::Held {
                            start,
                            until: i,
                            index,
                            by: Some(Holder::Argument { operand, call }),
                        }));
                }
                pointer
            } else {
                c
            };
            let Input::From(operand) = *input else {
                return Err(bad(i, "lost argument"));
            };
            let Input::From(position) = *entry else {
                return Err(bad(i, "missing argument position"));
            };
            let mut saved = super::enclosed::Saved {
                indices: BTreeSet::new(),
                position: Holder::Argument {
                    operand: position,
                    call,
                },
            };
            if c.operand != Some(operand)
                || end.is_none_or(|k| operand >= k)
                || self.points[operand] > c.first
            {
                return Err(bad(i, "argument order"));
            }
            match h.events[operand].action {
                Borrow { .. } | Lend { .. } if c.origin == Some(Origin::Issue(operand)) => {}
                Call { .. } if c.origin == Some(Origin::Result(operand)) => {}
                ref a
                    if a.reference_element()
                        .is_some_and(|k| c.origin == Some(Origin::Element(k))) => {}
                Lend { .. }
                    if c.origin.is_none()
                        && c.root.is_none()
                        && self.evidence.lent.get(&operand).is_some_and(|w| {
                            c.trail.iter().copied().eq(std::iter::once(w.index).chain(
                                self.evidence
                                    .forwarded
                                    .get(&operand)
                                    .into_iter()
                                    .flatten()
                                    .map(|p| p.index),
                            ))
                        }) =>
                {
                    if self.saved.insert(local, saved).is_some() {
                        return Err(bad(i, "two users of a temporary"));
                    }
                    self.evidence.arguments.insert(operand, local.index());
                    continue;
                }

                Read {
                    source,
                    mode: ref mode @ (Mode::Copy | Mode::Share | Mode::Move),
                    receipt,
                } if (*mode == Mode::Move)
                    == self.outline.vars[source.slot].kind.is_mutable_reference()
                    && h.shared
                        .references
                        .get(&receipt)
                        .is_some_and(|r| Some(r.origin) == c.origin && r.slot == source.slot) => {}
                _ => return Err(bad(i, "argument supplier")),
            }
            // A private join local can be assigned by another arm.
            // Attribute a last use to this input only for the selected
            // carrier and the lifetimes of its contributing names.
            // Keep every global demand when computing loan liveness.
            if let Some(all) = self.origins.get(&local) {
                let mut selected = c.trail.iter().copied().collect::<BTreeSet<_>>();
                for (_, _, origins) in self.named_inputs(&h.shared, &h.events, operand) {
                    selected.extend(origins);
                }
                selected.retain(|index| all.contains(index));
                self.last_operand.record(call, operand, &selected);
                saved.indices = selected;
                if self.saved.insert(local, saved).is_some() {
                    return Err(bad(i, "reused operand"));
                }
            }
            let mut issues = c.issues(&h.shared.results).to_vec();
            if let Some(base) = base.filter(|l| self.outline.named(*l).is_some()) {
                let [issue] = issues[..] else {
                    return Err(bad(i, "pointer issue"));
                };
                let loan = h.shared.loans.get(&issue).ok_or(bad(i, "pointer loan"))?;
                let start = self.points[operand] - 1;
                let pointer = self
                    .carriers
                    .at(base, start)
                    .ok_or(bad(i, "pointer source"))?;
                if self.outline.named(base) != Some(loan.owner)
                    || pointer.receipt != Some(loan.receipt)
                    || !self.live.uses(base, self.path[start])
                {
                    return Err(bad(start, "pointer receipt"));
                }
                if !pointer.issues(&h.shared.results).is_empty() {
                    issues.extend_from_slice(pointer.issues(&h.shared.results));
                    self.packed
                        .extend(pointer.trail.iter().map(|&index| super::format::Held {
                            start,
                            until: i,
                            index,
                            by: Some(Holder::Argument { operand, call }),
                        }));
                    self.last_operand.record(call, operand, &pointer.trail);
                }
            }

            if issues.is_empty() {
                continue;
            }
            let pending = Waiting { call, issues };
            if h.shared.arguments.insert(operand, pending).is_some() {
                return Err(bad(i, "reused argument"));
            }
            self.evidence.arguments.insert(operand, local.index());
        }

        let output = if result.is_reference() {
            let ty::Ref(r, _, _) = *b.local_decls[destination.local].ty.kind() else {
                return Err(bad(i, "unexpected call result"));
            };
            let ty::ReVar(v) = r.kind() else {
                return Err(bad(i, "result region"));
            };
            let from = instance.region(sig.output(), i)?;
            required.here.push([from, v.as_usize()]);
            Some(from)
        } else {
            None
        };
        let stored = super::stored::positions(tcx, b, sig, args, i)?;
        for p in &stored {
            required.here.push([p.actual, p.formal]);
        }
        edges.verify(&required, &instance.private, mid, i)?;
        let mut needs = BTreeSet::<Id>::new();
        let mut mutable_supplier = false;
        let mut leaves = BTreeSet::new();
        let mut selected = vec![];
        let mut trail = Vec::new();
        let mut seen = BTreeSet::new();
        if let Some(from) = output {
            let longer = edges.suppliers(&instance.private, from, mid);
            let permanent = edges.suppliers(&instance.private, 0, mid);
            for (position, region, origin, local) in actuals {
                if longer.contains(&region) && !permanent.contains(&region) {
                    let origin = match origin {
                        Some(o) => o,
                        None if matches!(inputs[position].address(&h.events),Input::From(k)
                            if self.evidence.lent.contains_key(k) && matches!(h.events[*k].action,Lend {value,..} if h.private_temporary(value))) =>
                        {
                            Origin::Literal
                        }
                        _ => return Err(bad(i, "missing result origin")),
                    };
                    selected.push(position);
                    if let Some(l) = local {
                        // Two operands can keep the same earlier loan alive.
                        // Preserve the order along each chain, once per issue.
                        trail.extend(
                            self.carriers
                                .at(l, i)
                                .ok_or(bad(i, "missing saved operand"))?
                                .trail
                                .iter()
                                .copied()
                                .filter(|k| seen.insert(*k)),
                        );
                    }
                    if let Input::From(k) = *inputs[position].address(&h.events) {
                        leaves.extend(h.shared.contributors(k));
                    }
                    let ty::Ref(_, _, permission) = *sig.inputs()[position].kind() else {
                        return Err(bad(i, "expected reference parameter"));
                    };
                    let heads = origin.issues(&h.shared.results);
                    // Check the permission at the input itself. A mutable
                    // result passed on to another function can depend on
                    // additional shared loans, even on this one input.
                    if permission.is_mut() && (!heads.is_empty() || result.is_mutable_reference()) {
                        match origin {
                            Origin::Issue(k)
                                if !h.shared.weakens(k)
                                    && matches!(
                                        h.events[k].action, Borrow {access, ..} | Lend {access,..} if access.kind != BorrowKind::Shared
                                    ) => {}
                            Origin::Result(k)
                                if !h.shared.weakens(k)
                                    && matches!(
                                        h.events[k].action, Call {ref result, ..} if result.is_mutable_reference()
                                    ) => {}
                            _ => return Err(bad(i, "missing mutable result input")),
                        }
                        mutable_supplier = true;
                    }
                    needs.extend(heads);
                }
            }
        }
        if result.is_mutable_reference() && (!mutable_supplier || needs.is_empty()) {
            return Err(bad(i, "no mutable supplier"));
        }
        if selected
            .into_iter()
            .ne(RequiredInput::direct(requires).map(|r| r.position))
        {
            return Err(bad(i, "wrong call requirements"));
        }
        self.evidence
            .instances
            .push(instance.record(call, loc, def, output, stored));
        let Some(output) = output else {
            return Ok(None);
        };
        h.shared.results.insert(call, needs.into_iter().collect());
        h.shared.contributing.insert(call, leaves);
        Ok(Some(Delivery {
            dest: destination.local,
            call,
            output,
            trail,
        }))
    }
}

#[test]
fn each_formal_needs_its_own_edge_at_the_call() {
    use super::{prove, Error, Machine};
    use crate::steps::{compiler_test::with_compiler, lowered};
    for (source, name, count) in [
        ("11/methods", "count", 1),
        ("11/holders", "literal", 2),
        ("11/holders", "repeated", 2),
        ("16/change", "distinct", 2),
        ("16/change", "together", 2),
        ("16/reservations", "through", 5),
        ("54/first_number", "change", 1),
        ("54/unused_id", "main", 1),
    ] {
        with_compiler(source, move |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let inspect = |change: &dyn Fn(&mut PoloniusInput)| {
                let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let mut h = m.trace().unwrap();
                let mut input = m.facts.input_facts.as_deref().unwrap().clone();
                change(&mut input);
                prove(&m, &input, &mut h)
            };
            let evidence = inspect(&|_| {}).unwrap();
            assert_eq!(evidence.formals.len(), count);
            for f in evidence.formals {
                let missing = inspect(&|raw| {
                    raw.subset_base.retain(|(_, r, _)| r.as_usize() != f.region);
                });
                assert!(matches!(
                    missing,
                    Err(Error::Loan {
                        reason: "formal region",
                        ..
                    })
                ));
                // Keep the complete global graph. Change only the point.
                let moved = inspect(&|raw| {
                    let point = raw.cfg_edge[0].0;
                    let edge = raw
                        .subset_base
                        .iter_mut()
                        .find(|(_, r, _)| r.as_usize() == f.region)
                        .unwrap();
                    assert_ne!(point, edge.2);
                    edge.2 = point;
                });
                assert!(matches!(
                    moved,
                    Err(Error::Loan {
                        reason: "call constraint",
                        ..
                    })
                ));
                let Actual::Local(local) = f.from else {
                    unreachable!()
                };
                let unused = inspect(&|raw| {
                    raw.var_used_at.retain(|(l, _)| l.index() != local);
                });
                assert!(matches!(
                    unused,
                    Err(Error::Loan {
                        reason: "MIR accesses",
                        ..
                    })
                ));
            }
        });
    }
}

#[test]
fn a_join_requires_both_input_edges_and_the_output_edge_on_this_call() {
    use super::{prove, Machine};
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("30/positions", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "ties")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let check = |alter: &dyn Fn(&mut PoloniusInput, &mut History)| {
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            alter(&mut input, &mut h);
            prove(&m, &input, &mut h)
        };
        let evidence = check(&|_, _| {}).unwrap();
        let join = evidence.formals[0].region;
        assert_eq!(join, evidence.formals[1].region);
        let from = |i: usize| {
            let Actual::Local(local) = evidence.formals[i].from else {
                unreachable!()
            };
            *evidence.single_path(local).unwrap().last().unwrap()
        };
        for source in [from(0), from(1), join] {
            assert!(check(&|input, _| {
                let other = input.cfg_edge[0].0;
                let edge = input
                    .subset_base
                    .iter_mut()
                    .find(|(a, _, _)| a.as_usize() == source)
                    .unwrap();
                assert_ne!(other, edge.2);
                edge.2 = other;
            })
            .is_err());
        }
        assert!(check(&|_, h| {
            let Call { requires, .. } = &mut h.events[5].action else {
                unreachable!()
            };
            requires.pop();
        })
        .is_err());
    });
}

#[test]
fn check_promises_separately_from_the_constraints_at_each_call() {
    use super::{prove, Machine};
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("31/through", |tcx, file| {
        for name in ["through", "again"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let inspect = |change: &dyn Fn(&mut PoloniusInput)| {
                let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let mut h = m.trace().unwrap();
                let mut input = m.facts.input_facts.as_deref().unwrap().clone();
                change(&mut input);
                prove(&m, &input, &mut h)
            };
            let proof = inspect(&|_| {}).unwrap();
            if name == "through" {
                let missing = inspect(&|raw| {
                    raw.known_placeholder_subset
                        .retain(|(a, b)| [a.as_usize(), b.as_usize()] != [1, 2]);
                });
                assert!(matches!(
                    missing,
                    Err(super::Error::Loan {
                        reason: "universal outlives assumptions",
                        ..
                    })
                ));
                continue;
            }
            let first = proof.formals[0].region;
            let last = proof.formals[1].region;
            // Remove the link through the middle region. A direct
            // shortcut preserves reachability but fails the edge check.
            let shortcut = inspect(&|raw| {
                let output = raw
                    .subset_base
                    .iter()
                    .find(|(_, b, _)| b.as_usize() == last)
                    .unwrap()
                    .1;
                let edge = raw
                    .subset_base
                    .iter_mut()
                    .find(|(a, _, _)| a.as_usize() == first)
                    .unwrap();
                assert_ne!(edge.1, output);
                edge.1 = output;
            });
            assert!(matches!(
                shortcut,
                Err(super::Error::Loan {
                    reason: "missing call constraint",
                    ..
                })
            ));
        }
    });
}

#[test]
fn a_direct_literal_needs_its_own_edge_even_for_a_statement() {
    use super::{prove, Machine};
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("35/literals", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "show")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let inspect = |change: &dyn Fn(&mut PoloniusInput)| {
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut raw = m.facts.input_facts.as_deref().unwrap().clone();
            change(&mut raw);
            prove(&m, &raw, &mut h)
        };
        let proof = inspect(&|_| {}).unwrap();
        assert_eq!(proof.formals.len(), 3);
        let mut seen = BTreeSet::new();
        for f in proof.formals {
            let Actual::Literal(v) = f.from else {
                unreachable!()
            };
            assert_eq!(f.region, 0);
            assert!(seen.insert(v));
            // Only the date changes. Demand in the undated graph
            // still reaches static.
            assert!(matches!(
                inspect(&|raw| {
                    let at = raw.cfg_edge[0].0;
                    let edge = raw
                        .subset_base
                        .iter_mut()
                        .find(|(a, b, _)| a.as_usize() == v && b.as_usize() == 0)
                        .unwrap();
                    assert_ne!(at, edge.2);
                    edge.2 = at;
                }),
                Err(super::Error::Loan {
                    reason: "call constraint",
                    ..
                })
            ));
        }
    });
}
