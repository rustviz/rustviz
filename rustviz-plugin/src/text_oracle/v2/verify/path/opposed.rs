//! Two alternatives in a checked graph need not be simultaneously
//! satisfiable. Do not turn incompatible tests into a runtime promise.
//! The operations, their prerequisite edges and the joins are unchanged.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, def::Res, HirId, QPath};

fn only<T>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

fn variable(e: &Expr<'_>) -> Option<HirId> {
    let ExprKind::Path(QPath::Resolved(None, path)) = e.kind else {
        return None;
    };
    let Res::Local(id) = path.res else {
        return None;
    };
    (!e.span.from_expansion()).then_some(id)
}

// These are already normalized outcomes of primitive integer
// comparisons. Operands representable by Compiler::condition are at
// most 127. A nonempty intersection contains a bound or its neighbour.
fn disjoint(a: (&str, &str), b: (&str, &str)) -> Option<bool> {
    let accepts = |op: &str, x: i64, y: i64| {
        Some(match op {
            "==" => x == y,
            "!=" => x != y,
            ">" => x > y,
            ">=" => x >= y,
            "<" => x < y,
            "<=" => x <= y,
            _ => return None,
        })
    };
    let (v, w) = (
        i64::from(a.1.parse::<u8>().ok()?),
        i64::from(b.1.parse::<u8>().ok()?),
    );
    for x in [v - 1, v, v + 1, w - 1, w, w + 1] {
        if accepts(a.0, x, v)? && accepts(b.0, x, w)? {
            return Some(false);
        }
    }
    Some(true)
}

impl Compiler<'_, '_> {
    // Distinguish the two-variable case from comparing a single
    // variable with a constant. Reproject the operands through HIR and
    // check the operator which defines the MIR switch input.
    fn equality(&self, (s, t): Edge, cue: &Cue) -> Option<(HirId, HirId, bool)> {
        let Cue::Comparison {
            written: Some(_),
            value,
            ..
        } = cue
        else {
            return None;
        };
        if self.single_cue(s, t)?.ne(cue) {
            return None;
        }
        let TerminatorKind::SwitchInt { discr, .. } = self.term(s)? else {
            return None;
        };
        let &[def] = self
            .definitions
            .get(&discr.place()?.as_local()?)?
            .as_slice()
        else {
            return None;
        };
        let (_, Rvalue::BinaryOp(bin, _)) = self.assignment(def)? else {
            return None;
        };
        let span = self.mir.source_info(def).span;
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        only(
            self.tcx
                .hir_owner_nodes(owner)
                .nodes
                .iter()
                .filter_map(|n| {
                    let hir::Node::Expr(e) = n.node else {
                        return None;
                    };
                    if !e.span.source_equal(span) || e.span.from_expansion() {
                        return None;
                    }
                    let ExprKind::Binary(op, a, b) = e.kind else {
                        return None;
                    };
                    let eq = match (op.node, *bin) {
                        (hir::BinOpKind::Eq, BinOp::Eq) => *value,
                        (hir::BinOpKind::Ne, BinOp::Ne) => !*value,
                        _ => return None,
                    };
                    Some((variable(a)?, variable(b)?, eq))
                }),
        )
    }

    fn incompatible(&self, p: &Proven) -> bool {
        let Some(Cue::All(terms)) = p.cue() else {
            return false;
        };
        let mut pairs = Vec::new();
        for (i, (_, _, a)) in terms.iter().enumerate() {
            for (j, (_, _, b)) in terms[..i].iter().enumerate() {
                match (a, b) {
                    (
                        Cue::Boolean {
                            tested: x,
                            value: u,
                        },
                        Cue::Boolean {
                            tested: y,
                            value: v,
                        },
                    ) if x.id == y.id && u != v => return true,
                    (
                        Cue::Comparison {
                            condition: Some((x, a, n)),
                            ..
                        },
                        Cue::Comparison {
                            condition: Some((y, b, m)),
                            ..
                        },
                    ) if x.id == y.id && disjoint((a, n), (b, m)) == Some(true) => return true,
                    (
                        Cue::Comparison {
                            condition: None, ..
                        },
                        Cue::Comparison {
                            condition: None, ..
                        },
                    ) => pairs.push((j, i)),
                    _ => (),
                }
            }
        }
        if pairs.is_empty() {
            return false;
        }
        let Some(last) = p.arm else { return false };
        let Some(mut edges) = self.prerequisites(last.0) else {
            return false;
        };
        edges.push(last);
        if edges.len() != terms.len()
            || edges
                .iter()
                .zip(terms)
                .any(|((s, t), (x, y, _))| x != &format!("{s:?}") || y != &format!("{t:?}"))
        {
            return false;
        }
        for (j, i) in pairs {
            let Some((x, y, u)) = self.equality(edges[j], &terms[j].2) else {
                continue;
            };
            let Some((a, b, v)) = self.equality(edges[i], &terms[i].2) else {
                continue;
            };
            if u != v && ((x == a && y == b) || (x == b && y == a)) {
                return true;
            }
        }
        false
    }

    // A switch inside a short-circuit expression alone does not select
    // the body. Require the entire inner test and its actual polarity.
    fn inner_choice(&self, p: &Proven) -> Option<BranchDescription> {
        let (s, t) = p.arm?;
        let Cue::All(terms) = p.cue()? else {
            return None;
        };
        let (from, to, cue) = terms.last()?;
        if *from != format!("{s:?}") || *to != format!("{t:?}") || self.single_cue(s, t)?.ne(cue) {
            return None;
        }
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        let span = self.mir.source_info(s).span;
        only(self.tcx.hir_owner_nodes(owner).nodes.iter().filter_map(|n|{
            let hir::Node::Expr(e)=n.node else{return None};
            let ExprKind::If(test,_,otherwise)=e.kind else{return None};
            let test=if let ExprKind::DropTemps(t)=test.kind{t}else{test};
            let (arg,negated)=if let ExprKind::Unary(hir::UnOp::Not,v)=test.kind{(v,true)}else{(test,false)};
            if test.span.from_expansion()||e.span.from_expansion()||!arg.span.source_equal(span)
                || !matches!(arg.kind,ExprKind::Path(_)|ExprKind::Binary(..))
                || !self.tcx.hir_parent_iter(e.hir_id).any(|(_,node)|{
                    matches!(node,hir::Node::Expr(outer) if matches!(outer.kind,ExprKind::If(..)|ExprKind::Loop(..)|ExprKind::Match(_,_,MatchSource::Normal))
                        && !outer.span.from_expansion() && outer.span.contains(e.span))
                }){return None}
            let (test,edges)=self.guard_switch(arg)?;
            let yes=(t==edges[1])!=negated;
            if test!=s || !edges.contains(&t) || (!yes && otherwise.is_none()){return None}
            Some(BranchDescription::Inner{expression:e.hir_id.local_id.as_u32(),negated,yes})
        }))
    }

    // Two distinct failed exits of the same guard can share one dot.
    // The first condition failed, or the RHS call returned true before
    // its negation. Match the issuer, both switches and the exact call.
    fn guard_choices(
        &self,
        p: &Proven,
        other: &Proven,
    ) -> Option<(BranchDescription, BranchDescription)> {
        let (Fact::End { loan: a, .. }, Fact::End { loan: b, .. }) = (p.fact(), other.fact())
        else {
            return None;
        };
        let (MarkWitness::Edge(s, t), MarkWitness::Edge(u, v)) =
            (&p.domain.witness, &other.domain.witness)
        else {
            return None;
        };
        if a.index? != b.index?
            || a.source != b.source
            || p.node != other.node
            || p.domain.body != other.domain.body
            || p.arm != Some((*s, *t))
            || other.arm != Some((*u, *v))
            || other.cue().is_some()
        {
            return None;
        }
        let (&issue, _) = self.bwf.borrow_set.location_map().get_index(a.index?)?;
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        only(
            self.tcx
                .hir_owner_nodes(owner)
                .nodes
                .iter()
                .filter_map(|n| {
                    let hir::Node::Arm(arm) = n.node else {
                        return None;
                    };
                    let guard = arm.guard?;
                    let ExprKind::Binary(op, left, right) = guard.kind else {
                        return None;
                    };
                    let ExprKind::Unary(hir::UnOp::Not, test) = right.kind else {
                        return None;
                    };
                    let ExprKind::MethodCall(_, receiver, [], _) = test.kind else {
                        return None;
                    };
                    variable(receiver)?;
                    if op.node != hir::BinOpKind::And
                        || guard.span.from_expansion()
                        || self.tcx.row_of(guard.span) != self.tcx.end_row_of(guard.span)
                        || !arm.pat.span.contains(self.mir.source_info(issue).span)
                        || !issue.dominates(*s, self.mir.basic_blocks.dominators())
                    {
                        return None;
                    }
                    let (first, edges) = self.guard_switch(left)?;
                    let (second, exits) = self.guard_switch(test)?;
                    if *s != first || *t != edges[0] || *u != second || *v != exits[1] {
                        return None;
                    }
                    self.guard_retirement(edges[1], &BTreeSet::from([second]))?;
                    let &[call] = self.prev.get(u)?.as_slice() else {
                        return None;
                    };
                    let TerminatorKind::Call {
                        func,
                        destination,
                        target: Some(next),
                        ..
                    } = self.term(call)?
                    else {
                        return None;
                    };
                    let TerminatorKind::SwitchInt { discr, .. } = self.term(*u)? else {
                        return None;
                    };
                    let typing = self.tcx.typeck(test.hir_id.owner);
                    if discr.place()? != *destination
                        || next.start_location() != *u
                        || typing.type_dependent_def_id(test.hir_id)? != func.const_fn_def()?.0
                        || typing.type_dependent_def_id(right.hir_id).is_some()
                        || !test.span.source_equal(self.mir.source_info(call).span)
                    {
                        return None;
                    }
                    let line = self.rows.get(&self.tcx.row_of(guard.span).0)?.0;
                    let written = self.tcx.sess.source_map().span_to_snippet(test.span).ok()?;
                    if !written
                        .chars()
                        .all(|c| c.is_alphanumeric() || "_.()".contains(c))
                    {
                        return None;
                    }
                    Some((
                        BranchDescription::Guard {
                            expression: guard.hir_id.local_id.as_u32(),
                            line,
                            right: test.hir_id.local_id.as_u32(),
                            later: format!("{u:?} -> {v:?}"),
                        },
                        BranchDescription::GuardCall {
                            expression: test.hir_id.local_id.as_u32(),
                            guard: guard.hir_id.local_id.as_u32(),
                            call: format!("{call:?}"),
                            written,
                        },
                    ))
                }),
        )
    }

    pub(in super::super) fn distinguish_choices(&self, out: &mut [Proven]) {
        for i in 0..out.len() {
            let p = &out[i];
            // A proved loop heading already separates previous passes
            // from the current test. The stored prerequisites may read
            // the same local before and after its next assignment.
            if p.execution.pass_heading.is_some() || !self.incompatible(p) {
                continue;
            }
            let pair = matches!(p.fact(), Fact::End { .. })
                .then(|| {
                    only(
                        out.iter()
                            .enumerate()
                            .filter_map(|(j, other)| Some((j, self.guard_choices(p, other)?))),
                    )
                })
                .flatten();
            let desc = if let Some((j, (first, second))) = pair {
                out[j].execution.branch_description = Some(Box::new(second));
                out[j]
                    .evidence
                    .push_str("; same guard, negated RHS call failed");
                first
            } else {
                self.inner_choice(p).unwrap_or(BranchDescription::Path)
            };
            out[i].execution.branch_description = Some(Box::new(desc));
            out[i]
                .evidence
                .push_str("; incompatible outcomes kept as separate static choices");
        }
    }
}
