//! A jump around an unreachable else retains the value written on the
//! real edge. Definite initialization at the common entry also has to
//! admit the imagined edge. Verify the two statements separately.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, def::Res, ExprKind, PatKind, QPath};

fn binding(e: &hir::Expr<'_>) -> Option<hir::HirId> {
    let ExprKind::Path(QPath::Resolved(None, path)) = e.kind else {
        return None;
    };
    let Res::Local(id) = path.res else {
        return None;
    };
    (!e.span.from_expansion()).then_some(id)
}

impl Compiler<'_, '_> {
    fn move_into(&self, l: Local) -> Option<(Location, Local)> {
        let &[at] = self.definitions.get(&l)?.as_slice() else {
            return None;
        };
        let (to, Rvalue::Use(Operand::Move(from))) = self.assignment(at)? else {
            return None;
        };
        (to.as_local()? == l).then_some((at, from.as_local()?))
    }

    // Match the source identities of the irrefutable binding, its input,
    // and both sides of the assignment against the transfer through MIR.
    fn written_bypass(
        &self,
        local: Local,
        exit: Location,
        bounds: (usize, usize),
    ) -> Option<[Location; 3]> {
        let (store, stage) = self.move_into(local)?;
        let (take, bound) = self.move_into(stage)?;
        let (let_at, input) = self.move_into(bound)?;
        self.run(let_at, take)?;
        self.run(take, store)?;
        self.run(store, exit)?;
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        let branch = self.mir.source_info(exit).span;
        if branch.is_dummy() || branch.from_expansion() {
            return None;
        }
        let mut source = self
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .iter()
            .filter_map(|h| {
                let hir::Node::Expr(e) = h.node else {
                    return None;
                };
                let ExprKind::If(test, yes, Some(_)) = e.kind else {
                    return None;
                };
                if !e.span.source_equal(branch) || e.span.from_expansion() {
                    return None;
                }
                let test = match test.kind {
                    ExprKind::DropTemps(t) => t,
                    _ => test,
                };
                let ExprKind::Let(let_expr) = test.kind else {
                    return None;
                };
                let PatKind::Binding(_, id, _, None) = let_expr.pat.kind else {
                    return None;
                };
                let ExprKind::Block(body, None) = yes.kind else {
                    return None;
                };
                let [statement] = body.stmts else { return None };
                let hir::StmtKind::Semi(expr) = statement.kind else {
                    return None;
                };
                let ExprKind::Assign(dst, src, _) = expr.kind else {
                    return None;
                };
                Some((e, yes, let_expr, id, dst, src))
            });
        let (e, yes, pat, id, dst, src) = source.next()?;
        let row = |e: &hir::Expr<'_>| Some(self.rows.get(&self.tcx.end_row_of(e.span).0)?.0);
        if source.next().is_some()
            || (row(yes)?, row(e)?) != bounds
            || binding(dst)? != self.declaration(local)?.id
            || binding(src)? != id
            || self.declaration(bound)?.id != id
            || binding(pat.init)? != self.declaration(input)?.id
            || !dst.span.source_equal(self.mir.source_info(store).span)
            || !src.span.source_equal(self.mir.source_info(take).span)
            || !pat.pat.span.source_equal(self.mir.source_info(let_at).span)
        {
            return None;
        }
        let (&split, &_) = self.run_through(let_at).iter().find(|(p, n)| {
            **n < 0 && matches!(self.term(**p), Some(TerminatorKind::FalseEdge { .. }))
        })?;
        let TerminatorKind::FalseEdge {
            real_target,
            imaginary_target,
        } = self.term(split)?
        else {
            return None;
        };
        let (yes, no) = (
            real_target.start_location(),
            imaginary_target.start_location(),
        );
        if !self.reachable.contains(&split)
            || !self.real_edge(split, yes)
            || self.reachable.contains(&no)
            || !pat.pat.span.source_equal(self.mir.source_info(split).span)
        {
            return None;
        }
        self.run(yes, let_at)?;
        Some([split, no, store])
    }
}

impl<'tcx> State<'_, 'tcx> {
    pub(in super::super) fn bypass_assignment(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &Proven,
        n: roxmltree::Node<'_, '_>,
    ) -> Option<[Location; 6]> {
        let Fact::Access {
            place,
            access: Access::Unavailable,
            copy: false,
            ..
        } = &p.fact
        else {
            return None;
        };
        let local = place.id.local;
        let MarkWitness::Span { from, to } = &p.domain.witness else {
            return None;
        };
        let (&[Cut::OnEdge(exit, join)], &[Cut::Before(end)]) = (from.as_slice(), to.as_slice())
        else {
            return None;
        };
        if join != end
            || join.statement_index != 0
            || !place.id.projection.is_empty()
            || c.shadowed.contains(&local)
            || p.arm.is_some()
            || p.cue.is_some()
            || n.attribute("data-rv-jump")? != "true"
            || n.attribute("data-rv-rule")? != "jump"
            || n.attribute("data-rv-kind")? != "line"
            || n.attribute("data-rv-state")? != "full_privilege"
            || n.attribute("data-rv-leg").is_some_and(|v| !v.is_empty())
            || !c.reachable.contains(&exit)
            || !c.real_edge(exit, join)
            || !matches!(c.term(exit), Some(TerminatorKind::Goto { .. }))
            || !c.tcx.is_lang_item(
                c.mir.local_decls[local].ty.ty_adt_def()?.did(),
                hir::LangItem::String,
            )
        {
            return None;
        }
        let &[a, b] = c.prev.get(&join)?.as_slice() else {
            return None;
        };
        let other = if a == exit {
            b
        } else if b == exit {
            a
        } else {
            return None;
        };
        // This is a normal Goto *inside* the imagined else. real_edge
        // additionally requires a reachable source, which this cannot be.
        if c.reachable.contains(&other)
            || c.next.get(&other)?.as_slice() != [join]
            || !matches!(c.term(other), Some(TerminatorKind::Goto { target }) if target.start_location()==join)
        {
            return None;
        }
        let bounds = (
            n.attribute("data-rv-line")?.parse().ok()?,
            n.attribute("data-rv-line-end")?.parse().ok()?,
        );
        if bounds.0 >= bounds.1 {
            return None;
        }
        let [split, missing, store] = c.written_bypass(local, exit, bounds)?;
        let mut work = vec![missing];
        let mut seen = BTreeSet::new();
        while let Some(at) = work.pop() {
            if !seen.insert(at) {
                continue;
            }
            if c.reachable.contains(&at) {
                return None;
            }
            if at != other {
                work.extend(c.next.get(&at)?)
            }
        }
        if !seen.contains(&other) {
            return None;
        }
        let place = Place::from(local);
        let paths = self.field_paths(place)?;
        let &[root] = paths.as_slice() else {
            return None;
        };
        if self.sample(c, place, &paths, exit)? != Access::Read {
            return None;
        }
        // The other edge contributes no value for this local. The join
        // includes both possibilities even though the jump is assigned.
        for (at, may_have_value) in [(split, false), (other, false), (join, true)] {
            self.seek(at, false);
            self.dead.seek_before_primary_effect(at);
            if self.dead.get().contains(local)
                || !self.uninit.get().contains(root)
                || self.init.get().contains(root) != may_have_value
            {
                return None;
            }
        }
        Some([split, missing, store, exit, other, join])
    }
}
