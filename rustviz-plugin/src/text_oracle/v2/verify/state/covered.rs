//! A straight stroke sometimes summarizes more than one visit to the
//! same owner. Recover the actual source interval before deriving a
//! permission. The coarser initialized-only receipt remains a fallback.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, def::Res, ExprKind, QPath};

struct Active {
    index: usize,
    target: Named,
    line: usize,
    kind: LoanKind,
    first: Location,
    last: Location,
}

fn plain(n: roxmltree::Node<'_, '_>) -> Option<(usize, usize)> {
    if !n.has_tag_name("line")
        || n.attribute("data-rv-kind")? != "line"
        || n.attribute("data-rv-state")? != "full_privilege"
        || n.has_attribute("data-rv-part")
        || n.has_attribute("data-rv-jump")
        || n.attribute("data-rv-leg").is_some_and(|s| !s.is_empty())
        || !n
            .attribute("class")?
            .split_whitespace()
            .any(|s| s == "solid")
    {
        return None;
    }
    let a = n.attribute("data-rv-line")?.parse().ok()?;
    let z = n.attribute("data-rv-line-end")?.parse().ok()?;
    (a < z).then_some((a, z))
}

impl Compiler<'_, '_> {
    // Work back from a loan that ends at the normal return of a
    // method call. The method comes from type checking, the receiver
    // from name resolution and the lender from the BorrowIndex.
    fn call_chain(
        &self,
        place: &Named,
        a: usize,
        z: usize,
        p: &Proven,
        all: &[Proven],
    ) -> Option<Active> {
        let Fact::End {
            loan,
            returning: Some(CallEnd::Named(_)),
            possible: None,
            ..
        } = p.fact()
        else {
            return None;
        };
        if loan.source != *place
            || loan.kind != LoanKind::Shared
            || p.cue.is_some()
            || p.arm.is_some()
        {
            return None;
        }
        let index = loan.index?;
        let (&issue, bd) = self.bwf.borrow_set.location_map().get_index(index)?;
        let holder = loan.receiver.as_ref()?;
        let l = holder.id.local;
        let MarkWitness::Edge(last, after) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            target: Some(ret),
            ..
        } = self.term(last)?
        else {
            return None;
        };
        if !self.real_edge(last, after)
            || ret.start_location() != after
            || bd.borrowed_place().as_local() != Some(place.id.local)
            || bd.assigned_place().as_local() != Some(l)
            || bd.kind() != BorrowKind::Shared
            || self.definitions.get(&l)?.as_slice() != [issue]
            || self.shadowed.contains(&l)
            || self.exposed.contains(&l)
            || !self.ends(issue, loan, last, after)
        {
            return None;
        }
        let call = self.mir.source_info(last).span;
        if call.from_expansion() || call.is_dummy() {
            return None;
        }
        let row = |s| Some(self.rows.get(&self.tcx.row_of(s).0)?.0);
        let end = |s| Some(self.rows.get(&self.tcx.end_row_of(s).0)?.0);
        if a < row(call)? || z > end(call)? || row(call)? == end(call)? {
            return None;
        }
        let def = func.const_fn_def()?.0;
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        let mut calls = self
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .iter()
            .filter_map(|n| {
                let hir::Node::Expr(e) = n.node else {
                    return None;
                };
                if !matches!(e.kind, ExprKind::MethodCall(..))
                    || !e.span.source_equal(call)
                    || e.span.from_expansion()
                    || self.tcx.typeck(owner).type_dependent_def_id(e.hir_id) != Some(def)
                {
                    return None;
                }
                Some(e)
            });
        let mut e = calls.next()?;
        if calls.next().is_some() {
            return None;
        }
        let mut bounds = BTreeSet::new();
        while let ExprKind::MethodCall(_, receiver, [], _) = e.kind {
            if e.span.from_expansion() {
                return None;
            }
            bounds.insert(end(e.span)?);
            e = receiver;
        }
        let ExprKind::Path(QPath::Resolved(None, path)) = e.kind else {
            return None;
        };
        let Res::Local(id) = path.res else {
            return None;
        };
        if self.declaration(l)?.id != id || e.span.from_expansion() || row(e.span)? != row(call)? {
            return None;
        }
        bounds.insert(row(e.span)?);
        if !bounds.contains(&a) || !bounds.contains(&z) {
            return None;
        }
        let mut uses = all.iter().filter_map(|q| {
            let Fact::LastUse { holder: used, .. } = q.fact() else {
                return None;
            };
            let MarkWitness::Point(Cut::At(point)) = q.domain.witness else {
                return None;
            };
            if used != holder
                || q.domain.body != p.domain.body
                || !self.mir.source_info(point).span.source_equal(e.span)
            {
                return None;
            }
            Some(point)
        });
        let first = uses.next()?;
        let (_, Rvalue::Ref(_, BorrowKind::Shared, source)) = self.assignment(first)? else {
            return None;
        };
        if uses.next().is_some()
            || source.local != l
            || source.projection[..] != [ProjectionElem::Deref]
        {
            return None;
        }
        self.run(issue, first)?;
        self.run(first, last)?;
        Some(Active {
            index,
            target: place.clone(),
            line: row(self.mir.source_info(issue).span)?,
            kind: LoanKind::Shared,
            first,
            last,
        })
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A return in an else block can share a row boundary with the
    // continuing case. Require the same discriminant, both resolved
    // variants, and the actual borrow feeding the let binding.
    fn continuing_loan(
        &self,
        place: &Named,
        a: usize,
        z: usize,
        p: &Proven,
        all: &[Proven],
    ) -> Option<Active> {
        let Fact::Store { dest, .. } = p.fact() else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let Cue::Enum {
            source,
            def,
            selected,
            choice: Choice::Variant(_),
            ..
        } = p.cue.as_ref()?
        else {
            return None;
        };
        let (decision, success) = p.arm?;
        if p.execution.pending_let != Some(z)
            || source != &place.id
            || !self.real_edge(decision, success)
            || dest.ty != Category::MutRef
            || !dest.id.projection.is_empty()
            || self.shadowed.contains(&dest.id.local)
            || !self.tcx.is_lang_item(*selected, hir::LangItem::OptionSome)
        {
            return None;
        }
        let (
            to,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                from,
            ),
        ) = self.assignment(at)?
        else {
            return None;
        };
        let [ProjectionElem::Downcast(_, variant), ProjectionElem::Field(f, ty)] =
            from.projection.as_slice()
        else {
            return None;
        };
        let scrutinee = self.mir.local_decls[place.id.local].ty.ty_adt_def()?;
        let loan = self.at_issue(at)?;
        let index = loan.index?;
        let (&issued, bw) = self.bwf.borrow_set.location_map().get_index(index)?;
        if at != issued
            || to.as_local() != Some(dest.id.local)
            || *to != bw.assigned_place()
            || *from != bw.borrowed_place()
            || from.local != place.id.local
            || scrutinee.variant(*variant).def_id != *selected
            || f.index() != 0
            || !self
                .tcx
                .is_lang_item(ty.ty_adt_def()?.did(), hir::LangItem::String)
            || loan.kind != LoanKind::Mutable
            || loan.source.id != PlaceId::new(self.tcx, *from)
            || loan.receiver.as_ref()? != dest
            || self.definitions.get(&dest.id.local)?.as_slice() != [at]
        {
            return None;
        }
        let span = self.mir.source_info(at).span;
        let line = self.rows.get(&self.tcx.row_of(span).0)?.0;
        if span.from_expansion() || span.is_dummy() || line >= a || z != a + 1 {
            return None;
        }
        let mut exits = all.iter().filter_map(|q| {
            let Fact::Drop {
                place: owner,
                scope_resource: Some(true),
                flag: false,
                exit: Some(edge),
                ..
            } = q.fact()
            else {
                return None;
            };
            let MarkWitness::Point(Cut::At(drop)) = q.domain.witness else {
                return None;
            };
            let Cue::Enum {
                source: other,
                def: test,
                selected: alternative,
                ..
            } = q.cue.as_ref()?
            else {
                return None;
            };
            let first = Location {
                block: drop.block,
                statement_index: 0,
            };
            let s = self.mir.source_info(first).span;
            if q.domain.body != p.domain.body
                || place != owner
                || q.arm != Some((decision, first))
                || other != source
                || test != def
                || !self
                    .tcx
                    .is_lang_item(*alternative, hir::LangItem::OptionNone)
                || *edge != loc(first)
                || !self.reachable.contains(&first)
                || self.run(first, drop).is_none()
                || s.from_expansion()
                || s.is_dummy()
                || self.rows.get(&self.tcx.row_of(s).0)?.0 != a
            {
                return None;
            }
            Some(first)
        });
        let failure = exits.next()?;
        if exits.next().is_some() {
            return None;
        }
        let (&split,_) = self.run_through(at).iter().find(|(q,j)| **j<0 &&
            matches!(self.term(**q),Some(TerminatorKind::FalseEdge{imaginary_target,..}) if imaginary_target.start_location()==failure))?;
        let &[test] = self.prev.get(&split)?.as_slice() else {
            return None;
        };
        if (test, split) != (decision, success)
            || !matches!(self.term(test), Some(TerminatorKind::SwitchInt { .. }))
            || !self.real_edge(test, split)
            || !self.real_edge(test, failure)
        {
            return None;
        }
        let first = at.successor_within_block();
        let last = self.mir.terminator_loc(at.block);
        let next = self.mir.source_info(last).span;
        if !self.real_edge(at, first)
            || !matches!(self.term(last), Some(TerminatorKind::SwitchInt { .. }))
            || next.from_expansion()
            || next.is_dummy()
            || self.rows.get(&self.tcx.row_of(next).0)?.0 != z
        {
            return None;
        }
        self.run(first, last)?;
        Some(Active {
            index,
            target: loan.source,
            line,
            kind: LoanKind::Mutable,
            first,
            last,
        })
    }
}

impl<'tcx> State<'_, 'tcx> {
    fn active_interval(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        place: &Named,
        active: &Active,
    ) -> Option<(Access, MarkWitness, SpanProof)> {
        let Active {
            index,
            kind,
            first,
            last,
            target,
            line,
        } = active;
        let witness = MarkWitness::Span {
            from: vec![Cut::Before(*first)],
            to: vec![Cut::Before(*last)],
        };
        let (run, span) = Self::sampling_points(c, &witness)?;
        let (&issue, bw) = c.bwf.borrow_set.location_map().get_index(*index)?;
        if !place.id.contains(&target.id)
            || PlaceId::new(c.tcx, bw.borrowed_place()) != target.id
            || span.cyclic
            || span.filtered
            || run.len() != c.run(*first, *last)? + 1
            || !run.contains(first)
            || !run.contains(last)
            || !self.active_at_all(c, *index, &run)
            || run.iter().any(|&point| {
                !issue.dominates(point, c.mir.basic_blocks.dominators())
                    || issue == point
                    || !c.continuous(*index, point)
            })
        {
            return None;
        }
        let root = Place::from(place.id.local);
        let paths = self.field_paths(root)?;
        // A shared caption also grants a read, which needs a positive
        // answer at every point. For a mutable variant payload only
        // deny a whole use, on the selected and initialized variant.
        let access = match kind {
            LoanKind::Shared => {
                for &at in &run {
                    if self.sample(c, root, &paths, at)? != Access::SharedLoan {
                        return None;
                    }
                }
                Access::SharedLoan
            }
            LoanKind::Mutable => {
                for &at in &run {
                    self.seek(at, false);
                    self.dead.seek_before_primary_effect(at);
                    if self.dead.get().contains(root.local)
                        || paths
                            .iter()
                            .any(|&p| !self.init.get().contains(p) || self.uninit.get().contains(p))
                    {
                        return None;
                    }
                }
                Access::Constraint {
                    target: target.clone(),
                    specific: false,
                    mutable: true,
                    line: *line,
                    loan: *index,
                    guarded: false,
                    through: false,
                    entire: true,
                }
            }
            _ => return None,
        };
        Some((access, witness, span))
    }

    pub(in super::super) fn covered_loans(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        out: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
    ) {
        for i in 0..out.len() {
            let p = &out[i];
            let Fact::Access {
                place,
                access: Access::Initialized,
                holder: None,
                span,
                copy: false,
                ..
            } = p.fact()
            else {
                continue;
            };
            if place.ty != Category::Value
                || !place.id.projection.is_empty()
                || c.shadowed.contains(&place.id.local)
                || p.arm.is_some()
                || p.cue.is_some()
                || p.execution.connector_loan.is_some()
                || !span.filtered
                || !matches!(p.domain.witness, MarkWitness::Union(_))
            {
                continue;
            }
            let Some((a, z)) = nodes.get(p.node()).copied().and_then(plain) else {
                continue;
            };
            let mut cases = out
                .iter()
                .filter(|q| q.domain.body == p.domain.body)
                .filter_map(|q| {
                    c.call_chain(place, a, z, q, out)
                        .or_else(|| c.continuing_loan(place, a, z, q, out))
                });
            let Some(active) = cases.next() else { continue };
            if cases.next().is_some() {
                continue;
            }
            let Some((proved, witness, proof)) = self.active_interval(c, place, &active) else {
                continue;
            };
            let p = &mut out[i];
            let Fact::Access { access, span, .. } = &mut p.fact else {
                continue;
            };
            *span = proof;
            *access = proved;
            p.domain.witness = witness;
            p.execution.connector_loan = Some(active.kind);
            p.evidence = format!(
                "bw{} {:?} on {:?} at every one of {} live cuts from {:?} to {:?} in L{a}..L{z}",
                active.index,
                active.kind,
                active.target.id,
                span.samples,
                active.first,
                active.last
            );
        }
    }
}

impl<'tcx> State<'_, 'tcx> {
    /// An entry sample for a field column cannot speak for the interval
    /// between the field loan and a later reborrow through its holder.
    /// Recover the two endpoints and check the exact field throughout.
    pub(super) fn returned_field(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        r: &Request,
        n: roxmltree::Node<'_, '_>,
        all: &[Proven],
        a: usize,
        z: usize,
    ) -> Option<Proven> {
        let Question::Access(subject) = &r.question else {
            return None;
        };
        if n.attribute("data-rv-rule")? != "receipt loan_end"
            || !n.has_tag_name("g")
            || n.attribute("data-rv-kind")? != "line"
            || n.attribute("data-rv-state")? != "full_privilege"
            || !n.attribute("data-rv-leg")?.is_empty()
            || n.has_attribute("data-rv-part")
            || !matches!(
                r.domain.witness,
                MarkWitness::Point(Cut::Before(Location::START))
            )
            || !matches!(
                subject.projection.as_slice(),
                [
                    crate::facts::EndProjection::Deref,
                    crate::facts::EndProjection::Field(_)
                ]
            )
            || a >= z
            || c.shadowed.contains(&subject.local)
            || r.arm_edge.is_some()
            || c.named(Place::from(subject.local))?.ty != Category::MutRef
        {
            return None;
        }
        let field = Self::typed_fields(c, Place::from(subject.local), &subject.projection, true)?;
        let place = c.named(field)?;
        let ty = field.ty(c.mir, c.tcx).ty;
        if place.id != *subject
            || place.ty != Category::Value
            || !c
                .tcx
                .is_lang_item(ty.ty_adt_def()?.did(), hir::LangItem::String)
            || n.attribute("data-rv-label")
                .or_else(|| n.attribute("data-rv-var"))?
                != place.name
        {
            return None;
        }
        let src = |q: Location| {
            let s = c.mir.source_info(q).span;
            if s.is_dummy() || s.from_expansion() {
                return None;
            }
            Some((
                c.rows.get(&c.tcx.row_of(s).0)?.0,
                c.rows.get(&c.tcx.end_row_of(s).0)?.0,
            ))
        };
        let mut pairs = all.iter().filter_map(|p| {
            let Fact::Borrow { loan, .. } = p.fact() else {
                return None;
            };
            let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
                return None;
            };
            if p.arm.is_some()
                || p.cue.is_some()
                || p.domain.body != r.domain.body
                || loan.source != place
                || loan.kind != LoanKind::Mutable
                || src(issue)? != (a, a)
            {
                return None;
            }
            let k = loan.index?;
            let holder = loan.receiver.as_ref()?;
            let (&at, bw) = c.bwf.borrow_set.location_map().get_index(k)?;
            if holder.ty != Category::MutRef
                || !holder.id.projection.is_empty()
                || at != issue
                || c.definitions.get(&holder.id.local)?.as_slice() != [issue]
                || bw.borrowed_place() != field
                || bw.assigned_place().as_local() != Some(holder.id.local)
                || !matches!(
                    bw.kind(),
                    BorrowKind::Mut {
                        kind: MutBorrowKind::Default
                    }
                )
                || c.shadowed.contains(&holder.id.local)
            {
                return None;
            }
            let mut last = all.iter().filter_map(|u| {
                let Fact::LastUse {
                    holder: h,
                    definition,
                } = u.fact()
                else {
                    return None;
                };
                let MarkWitness::Point(Cut::At(end)) = u.domain.witness else {
                    return None;
                };
                if h != holder
                    || definition != &format!("{issue:?}")
                    || u.domain.body != p.domain.body
                    || u.arm.is_some()
                    || u.cue.is_some()
                    || src(end)? != (z, z)
                {
                    return None;
                }
                let (
                    _,
                    Rvalue::Ref(
                        _,
                        BorrowKind::Mut {
                            kind: MutBorrowKind::Default,
                        },
                        used,
                    ),
                ) = c.assignment(end)?
                else {
                    return None;
                };
                (used.local == holder.id.local && used.projection[..] == [ProjectionElem::Deref])
                    .then_some(end)
            });
            let end = last.next()?;
            if last.next().is_some()
                || issue.block != end.block
                || !matches!(c.mir[end.block].terminator().kind, TerminatorKind::Return)
            {
                return None;
            }
            Some((issue, end, loan))
        });
        // A dot and an arrow can both state the same issue. Their
        // BorrowIndex, holder, field, and final use must all agree.
        let (issue, last, loan) = pairs.next()?;
        if pairs.any(|other| other != (issue, last, loan)) {
            return None;
        }
        let first = issue.successor_within_block();
        if !c.normal_step(issue, first) {
            return None;
        }
        let k = loan.index?;
        let mut domain = r.domain.clone();
        domain.witness = MarkWitness::Span {
            from: vec![Cut::Before(first)],
            to: vec![Cut::Before(last)],
        };
        let (run, span) = Self::sampling_points(c, &domain.witness)?;
        if span.cyclic
            || span.filtered
            || run.len() != c.run(first, last)? + 1
            || !self.active_at_all(c, k, &run)
            || run.iter().any(|&at| {
                self.loans_of_fields(c, subject.local, at).as_deref()
                    != Some(std::slice::from_ref(loan))
            })
        {
            return None;
        }
        let fact = Fact::Access {
            place,
            access: Access::ExclusiveLoan,
            span,
            copy: false,
            owned_type: None,
            holder: None,
            readable_fields: vec![],
            gap: None,
            iterator: false,
            cleanup_holder: None,
        };
        Some(Proven{execution:Execution{connector_loan:Some(LoanKind::Mutable),..Default::default()},
            last_read:None,contrast:None,both:None,approach:None,node:r.node,domain,departure:None,
            route:vec![],arm:None,cue:None,expansion:None,capture:None,
            fact,evidence:format!("bw{k} on {field:?} from {issue:?} through the last direct reborrow at {last:?}, {} live cuts",run.len()),
            order:(0,0,0),context:r.folded.clone()})
    }
}
