//! What rustc has of one borrow: which calls get it one after the other, and
//! who has it when the statement is over. The only source of a sentence that
//! something is borrowed: who, and until when, comes from here, never from the
//! way the line is written.
use super::*;
use super::claim::Then;
use crate::facts::LoanInfo;
use rustc_middle::mir::{Local, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind, RETURN_PLACE};
use std::collections::BTreeSet;

impl<'tcx> Account<'_, 'tcx> {
    /// The calls that get this borrow, in their order, each with whether what
    /// it gives back carries the borrow on. Followed through the steps the
    /// source doesn't write (`&*x`), until a variable has it: that one, or the
    /// function's result.
    pub(super) fn passes_through(&self, l: &LoanInfo) -> (Vec<(Location, bool)>, Option<Local>) {
        let Some((from, _)) = self.issue_point(l) else { return (vec![], None) };
        let tracked = self.is_tracked(l.loan);
        let user = |x: Local| self.facts.bindings.locals.contains_key(&x) && !self.hidden(x);
        // Which values hold it, and how deep: 0, it is the borrow itself; 1, a
        // reference to such a one; and so on.
        let (mut held, mut out): (BTreeMap<Local, usize>, Vec<(Location, bool)>) = (BTreeMap::new(), vec![]);
        // (Not the way into a Box.)
        let layers = |p: &rustc_middle::mir::Place<'tcx>| p.iter_projections().filter(|(q, s)| *s == ProjectionElem::Deref && q.ty(&self.body.local_decls, self.tcx).ty.is_ref()).count();
        // (Read behind the borrow itself, it is a copy.)
        let read = |held: &BTreeMap<Local, usize>, o: &Operand<'tcx>| o.place().and_then(|p| held.get(&p.local)?.checked_sub(layers(&p)));
        let (mut b, mut i) = (from.block, from.statement_index);
        for _ in 0..40 {
            for (n, st) in self.body[b].statements.iter().enumerate().skip(i) {
                let StatementKind::Assign(a) = &st.kind else { continue };
                let deep = if b == from.block && n == from.statement_index { Some(0) } else { match &a.1 {
                    Rvalue::Use(o, ..) | Rvalue::Cast(_, o, _) => read(&held, o),
                    // (`&*r` is `r`'s borrow once more, `&r` one layer around it; behind
                    // a further shared reference only that one's borrow goes on.)
                    Rvalue::Ref(_, _, p) => held.get(&p.local).and_then(|d| (d + 1).checked_sub(layers(p))),
                    Rvalue::Aggregate(_, ops) => ops.iter().filter_map(|o| read(&held, o)).min(),
                    _ => None,
                } };
                if let Some(d) = deep { if user(a.0.local) || a.0.local == RETURN_PLACE { return (out, Some(a.0.local)); } held.insert(a.0.local, d); }
            }
            let at = self.body.terminator_loc(b);
            if let TerminatorKind::Call { args, destination, target, .. } = &self.body[b].terminator().kind {
                let with: Vec<usize> = args.iter().enumerate().filter(|(_, a)| read(&held, &a.node).is_some()).map(|x| x.0).collect();
                if !with.is_empty() {
                    let on = self.gives_reference(at) && target.is_some_and(|t| if tracked { self.in_force(l.loan, (t.start_location(), None)) } else { with.iter().any(|i| self.hands_on(at, *i)) });
                    out.push((at, on));
                    if !on { return (out, None); }
                    if user(destination.local) || destination.local == RETURN_PLACE { return (out, Some(destination.local)); }
                    held.insert(destination.local, 0);
                }
            }
            let [next] = self.executable(b)[..] else { return (out, None) };
            (b, i) = (next, 0);
        }
        (out, None)
    }

    /// The reference itself is an argument of a call, as the source writes it
    /// (`entry(word)`, not `word.len()`): a copy of it goes in.
    pub(super) fn handed_over(&self, l: &LoanInfo) -> bool {
        use rustc_hir::{ExprKind, Node};
        let Some((from, _)) = self.issue_point(l) else { return false };
        let Some(StatementKind::Assign(made)) = self.body[from.block].statements.get(from.statement_index).map(|s| &s.kind) else { return false };
        // (Of the same type: `&Box<T>` for a `&T` is made anew.)
        let same = l.lender_place.as_ref().and_then(|p| p.projection.split_last().map(|(_, q)| PlaceId { local: p.local, projection: q.to_vec() })).and_then(|r| self.ty(&r))
            .is_some_and(|t| self.tcx.erase_and_anonymize_regions(t) == self.tcx.erase_and_anonymize_regions(self.body.local_decls[made.0.local].ty));
        let Some(&(at, _)) = self.passes_through(l).0.first() else { return false };
        // (`step()` calls through the reference: nothing is handed over.)
        let TerminatorKind::Call { args, call_source: rustc_middle::mir::CallSource::Normal, .. } = &self.body[at.block].terminator().kind else { return false };
        let Some(n) = args.iter().position(|a| a.node.place().is_some_and(|p| p.local == made.0.local)) else { return false };
        let Node::Expr(call) = self.tcx.hir_node(rustc_utils::BodyExt::location_to_hir_id(self.body, at)) else { return false };
        same && match call.kind { ExprKind::MethodCall(..) => n > 0, ExprKind::Call(..) => !call.span.from_expansion(), _ => false }
    }
    /// By the function's signature its result can come from this argument: they
    /// share a lifetime, or a type that can hold one.
    fn hands_on(&self, at: Location, arg: usize) -> bool {
        use rustc_middle::ty::{GenericArgKind, TyKind};
        let TerminatorKind::Call { func, .. } = &self.body[at.block].terminator().kind else { return true };
        let Some((id, _)) = func.const_fn_def() else { return true };
        let sig = self.tcx.fn_sig(id).instantiate_identity().skip_norm_wip().skip_binder();
        let holds = |t: rustc_middle::ty::Ty<'tcx>| t.walk().filter_map(|a| match a.kind() { GenericArgKind::Lifetime(r) => Some(format!("{r:?}")), GenericArgKind::Type(t) if matches!(t.kind(), TyKind::Param(_) | TyKind::Alias(..)) => Some(format!("{t:?}")), _ => None }).collect::<BTreeSet<_>>();
        let Some(from) = sig.inputs().get(arg) else { return true };
        // (What the result is, the caller chooses, `collect::<Vec<&str>>()`: it can be made of anything that goes in.)
        let chosen = sig.output().walk().filter_map(|a| a.as_type()).any(|t| matches!(t.kind(), TyKind::Param(_)) && !sig.inputs().iter().any(|i| i.walk().any(|a| a.as_type() == Some(t))));
        chosen || !holds(*from).is_disjoint(&holds(sig.output()))
    }

    /// A borrow that no variable gets and that is over on its line: the call's
    /// own, or until which call what it gives back keeps it.
    pub(super) fn the_calls_own(&self, l: &LoanInfo) -> Then {
        let (calls, holder) = self.passes_through(l);
        let shown = |at: Location| self.written_call(at).or_else(|| self.operator(at)).or_else(|| self.indexes(at).then(|| "the indexing".to_owned()));
        // (Behind this call the borrow can still be there: rustc knows, or there is only the call's type to go by.)
        let goes_on = |at: Location| !self.is_tracked(l.loan) && !at_a_macro(self, at) || matches!(&self.body[at.block].terminator().kind, TerminatorKind::Call { target: Some(t), .. } if self.is_tracked(l.loan) && self.in_force(l.loan, (t.start_location(), None)));
        match calls.iter().find(|c| shown(c.0).is_some()) {
            // (All of a macro is one call to the reader.)
            // (Its result goes into something that keeps it: `handles.push(s.spawn(…))`.)
            Some((_, true)) if calls.iter().find(|c| !c.1).filter(|c| goes_on(c.0)).and_then(|c| self.can_take(c.0.block)).is_some() => Then::For(super::claim::Names::All(vec![calls.iter().find(|c| !c.1).and_then(|c| self.can_take(c.0.block)).unwrap()])),
            Some((a, true)) => match calls.iter().find(|c| !c.1).and_then(|c| shown(c.0)) {
                Some(f) if f.ends_with('!') && shown(*a).as_ref() == Some(&f) => Then::OnlyHere,
                Some(f) => Then::ResultKeeps(f),
                None if holder.is_none() && !self.bound_from(calls.last().map(|c| c.0)).is_empty() => Then::For(super::claim::Names::All(self.bound_from(calls.last().map(|c| c.0)).into_iter().map(|v| self.root(&PlaceId::local(v))).collect())),
                None if self.the_test_holds(l).is_some() => Then::For(super::claim::Names::All(vec![self.the_test_holds(l).unwrap().into()])),
                // (Through a reference rustc follows no borrow: that nothing has it any more, nobody knows.)
                None if holder.is_none() && !self.is_tracked(l.loan) => Then::For(super::claim::Names::All(vec!["something else".into()])),
                None => match holder { Some(RETURN_PLACE) => Then::CallerGets(self.caller()), Some(v) => Then::For(super::claim::Names::All(vec![self.root(&PlaceId::local(v))])), None => Then::ResultOver },
            },
            // (Something that call was given has it now: `v.push(&mut x)`.)
            Some((a, false)) if self.is_tracked(l.loan) && matches!(&self.body[a.block].terminator().kind, TerminatorKind::Call { target: Some(t), .. } if self.in_force(l.loan, (t.start_location(), None))) => {
                let TerminatorKind::Call { target: Some(t), .. } = &self.body[a.block].terminator().kind else { return Then::OnlyHere };
                let who: Vec<_> = self.named_keepers(l.loan, (t.start_location(), None)).into_iter().map(|v| self.root(&PlaceId::local(v))).collect();
                Then::For(super::claim::Names::All(if who.is_empty() { vec!["something else".into()] } else { who }))
            }
            // (The same through a reference, where rustc follows no loan: what the call can change can keep it.)
            Some((a, false)) if !self.is_tracked(l.loan) && !at_a_macro(self, *a) => match self.can_take(a.block) { Some(who) => Then::For(super::claim::Names::All(vec![who])), None => Then::OnlyHere },
            _ => Then::OnlyHere,
        }
    }
    /// What else this call gets by `&mut` and that can hold a reference: `log.push(name)`.
    fn can_take(&self, b: BasicBlock) -> Option<super::claim::Name> {
        let TerminatorKind::Call { args, func, .. } = &self.body[b].terminator().kind else { return None };
        // (`visit(line)`: the closure itself is what is called.)
        let own = func.const_fn_def().is_some_and(|(d, _)| self.tcx.item_name(d).as_str().starts_with("call"));
        args.iter().skip(usize::from(own)).find_map(|a| {
            let t = a.node.ty(&self.body.local_decls, self.tcx);
            if !t.ref_mutability().is_some_and(|m| m.is_mut()) || !t.peel_refs().walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)) || a.as_type().is_some_and(|t| t.is_ref())) { return None; }
            let from = a.node.place()?.local;
            // (The argument can be made before another one's call.)
            let made = self.body.basic_blocks.iter().filter(|d| !d.is_cleanup).flat_map(|d| &d.statements).find_map(|s| match &s.kind { StatementKind::Assign(x) if x.0.as_local() == Some(from) => match &x.1 { Rvalue::Ref(_, _, p) => Some(p.local), Rvalue::Use(o, ..) => o.place().map(|p| p.local), _ => None }, _ => None }).unwrap_or(from);
            // (Without a name it is what has the borrow already: the iterator of `v.iter().any(…)`.)
            self.facts.bindings.locals.contains_key(&made).then(|| self.root(&PlaceId::local(made)))
        })
    }
    /// The variables that what a loop hands out goes into, one after the other,
    /// other than its own: by the assignments and calls of the code.
    fn passed_on(&self, from: BTreeSet<Local>) -> BTreeSet<Local> {
        // (`seen.insert(*word)`: what lies behind it is a value of its own, and takes nothing of this borrow along.)
        let front = |p: &rustc_middle::mir::Place<'tcx>| !p.iter_projections().any(|(q, s)| s == ProjectionElem::Deref && q.ty(&self.body.local_decls, self.tcx).ty.is_ref());
        let layers = |p: &rustc_middle::mir::Place<'tcx>| p.iter_projections().filter(|(q, s)| *s == ProjectionElem::Deref && q.ty(&self.body.local_decls, self.tcx).ty.is_ref()).count();
        let (mut has, mut grown) = (from.clone(), true);
        while grown {
            grown = false;
            for b in self.body.basic_blocks.iter().filter(|b| !b.is_cleanup) {
                for s in &b.statements {
                    let StatementKind::Assign(a) = &s.kind else { continue };
                    let holds = |o: &Operand<'tcx>| o.place().is_some_and(|p| has.contains(&p.local) && front(&p)) && o.ty(&self.body.local_decls, self.tcx).walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)) || a.as_type().is_some_and(|t| t.is_ref()));
                    let takes = match &a.1 { Rvalue::Use(o, ..) | Rvalue::Cast(_, o, _) => holds(o), Rvalue::Aggregate(_, ops) => ops.iter().any(holds),
                        // (`&*item`: the same borrow once more.)
                        Rvalue::Ref(_, _, p) => has.contains(&p.local) && layers(p) == 1, _ => false };
                    if takes && has.insert(a.0.local) { grown = true; }
                }
                // (`map.entry(word)`: what a call can change, it can put it into; and its result can have it.)
                if let TerminatorKind::Call { args, destination, func, .. } = &b.terminator().kind {
                    let own = func.const_fn_def().is_some_and(|(d, _)| self.tcx.item_name(d).as_str().starts_with("call"));
                    let lent = |t: rustc_middle::ty::Ty<'tcx>| t.walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)) || a.as_type().is_some_and(|t| t.is_ref()));
                    if !args.iter().any(|a| a.node.place().is_some_and(|p| has.contains(&p.local) && front(&p)) && lent(a.node.ty(&self.body.local_decls, self.tcx))) { continue; }
                    let into: Vec<Local> = args.iter().skip(usize::from(own)).filter(|a| { let t = a.node.ty(&self.body.local_decls, self.tcx); t.ref_mutability().is_some_and(|m| m.is_mut()) && lent(t.peel_refs()) }).filter_map(|a| a.node.place()).filter_map(|p| self.body.basic_blocks.iter().filter(|d| !d.is_cleanup).flat_map(|d| &d.statements).find_map(|s| match &s.kind { StatementKind::Assign(x) if x.0.local == p.local => match &x.1 { Rvalue::Ref(_, _, q) => Some(q.local), _ => None }, _ => None })).collect();
                    let result = lent(destination.ty(&self.body.local_decls, self.tcx).ty).then_some(destination.local);
                    for v in into.into_iter().chain(result) { if has.insert(v) { grown = true; } }
                }
            }
        }
        has.into_iter().filter(|v| !from.contains(v) && self.facts.bindings.locals.contains_key(v) && !self.hidden(*v)).collect()
    }

    /// The variables a pattern makes of what this call gives (`let Some(x) = f(y) else …`).
    pub(super) fn bound_from(&self, call: Option<Location>) -> BTreeSet<Local> {
        let Some(TerminatorKind::Call { destination, .. }) = call.map(|c| &self.body[c.block].terminator().kind) else { return BTreeSet::new() };
        // (Through what `?` and a pattern take apart, step by step.)
        let assigns: Vec<_> = self.body.basic_blocks.iter().filter(|b| !b.is_cleanup).flat_map(|b| &b.statements).filter_map(|s| match &s.kind { StatementKind::Assign(a) => Some(a), _ => None }).collect();
        let (mut from, mut out) = (BTreeSet::from([destination.local]), BTreeSet::new());
        loop {
            let mut grown = false;
            for a in &assigns {
                // (What lies behind it is a value of its own: `let first = v[0];`)
                let own = |p: &rustc_middle::mir::Place<'tcx>| from.contains(&p.local) && !p.iter_projections().any(|(q, s)| s == ProjectionElem::Deref && q.ty(&self.body.local_decls, self.tcx).ty.is_ref());
                let takes = match &a.1 { Rvalue::Use(o, ..) | Rvalue::Cast(_, o, _) => o.place().is_some_and(|p| own(&p)), Rvalue::Ref(_, _, p) => from.contains(&p.local), _ => false };
                let Some(to) = a.0.as_local().filter(|to| takes && self.has_lifetime(&PlaceId::local(*to))) else { continue };
                grown |= if self.facts.bindings.locals.contains_key(&to) && !self.hidden(to) { out.insert(to) } else { from.insert(to) };
            }
            if !grown { return out; }
        }
    }

    /// The variables that still have it once the loops that hold it are over.
    pub(super) fn after_the_loop(&self, l: &LoanInfo) -> BTreeSet<Local> {
        if !self.is_tracked(l.loan) || !self.facts.iterators.iter().any(|i| i.loans.contains(&l.loan) || i.bindings.iter().any(|b| b.loans.contains(&l.loan))) {
            let own: BTreeSet<Local> = self.facts.iterators.iter().filter(|i| i.loans.contains(&l.loan) || i.site.source_callsite().contains(l.issue.map_or(i.site, |at| self.body.source_info(at).span).source_callsite())).flat_map(|i| i.bindings.iter().map(|b| b.local)).collect();
            return self.passed_on(own);
        }
        let of: Vec<Location> = self.facts.iterators.iter().filter(|i| i.loans.contains(&l.loan) || i.bindings.iter().any(|b| b.loans.contains(&l.loan))).map(|i| i.next).collect();
        // (The first loop that takes it: what a later one goes over has it from somebody.)
        let of: Vec<Location> = of.iter().copied().filter(|n| !of.iter().any(|m| m != n && self.can_reach(*m, *n) && !self.can_reach(*n, *m))).collect();
// (Where the ways leave them.)
        let within = |b: BasicBlock| of.iter().any(|n| self.can_reach(self.body.terminator_loc(b), *n));
        let exits: Vec<Location> = self.body.basic_blocks.indices().filter(|b| !self.body[*b].is_cleanup && !within(*b) && self.preds(*b).iter().any(|p| within(*p))).map(|b| b.start_location()).collect();
        let own: BTreeSet<Local> = self.facts.iterators.iter().filter(|i| of.contains(&i.next)).flat_map(|i| i.bindings.iter().map(|b| b.local))
            // (`lines.by_ref()`: what it hands out has nothing of this borrow.)
            .filter(|v| self.body.basic_blocks.indices().filter(|b| within(*b)).any(|b| self.named_keepers(l.loan, (b.start_location(), None)).contains(v))).collect();
        let further = self.passed_on(own).into_iter().filter(|v| exits.iter().any(|l| self.read_again(*v, (*l, None))));
        self.body.basic_blocks.indices().filter(|b| !self.body[*b].is_cleanup && !within(*b) && self.preds(*b).iter().any(|p| within(*p) && of.iter().any(|n| self.can_reach(*n, self.body.terminator_loc(*p)))))
            .flat_map(|b| self.named_keepers(l.loan, (b.start_location(), None))).filter(|v| !self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == *v))).chain(further).collect()
    }

    /// All variables of one pattern that get it with this one (`Some((key, value))`).
    pub(super) fn with_it(&self, l: &LoanInfo, v: Local) -> BTreeSet<Local> {
        let (home, row) = (self.home(v), self.declared_on(v));
        let same: Vec<Local> = self.declared.keys().copied().filter(|o| self.declared_on(*o) == row && self.home(*o) == home).collect();
        self.points.values().flatten().flat_map(|p| self.named_keepers(l.loan, (*p, None))).filter(|k| *k == v || same.contains(k)).chain([v]).collect()
    }

    /// No variable has it, and it goes on below its line: what a `match`, an `if
    /// let` or a `while let` looks at.
    pub(super) fn the_test_holds(&self, l: &LoanInfo) -> Option<&'static str> {
        use crate::row_space::RowOf;
        use rustc_hir::{ExprKind, LoopSource, MatchSource, Node};
        let (at, _) = self.issue_point(l)?;
        let row = self.row_at(at);
        if self.ends_of(l.loan).all(|e| e.row <= row) { return None; }
        let span = self.body.source_info(at).span.source_callsite();
        let id = rustc_utils::BodyExt::location_to_hir_id(self.body, at);
        std::iter::once(self.tcx.hir_node(id)).chain(self.tcx.hir_parent_iter(id).map(|x| x.1)).find_map(|n| match n {
            Node::Expr(e) => match e.kind {
                ExprKind::Match(on, _, MatchSource::Normal) if on.span.source_callsite().contains(span) && self.tcx.row_of(e.span.source_callsite()).0 <= row => Some("the match"),
                ExprKind::If(c, ..) if c.span.source_callsite().contains(span) => Some("the if"),
                ExprKind::Loop(_, _, LoopSource::While, _) => Some("the while"),
                _ => None,
            },
            _ => None,
        })
    }
}

/// The call stands in a macro of the standard library (`write!`): what it formats it keeps nothing of.
fn at_a_macro(a: &Account<'_, '_>, at: Location) -> bool { a.body.source_info(at).span.from_expansion() }
