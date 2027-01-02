//! Pair a consumer with the operations which feed its switch. On a
//! bypass the first such operation can have *no* input or switch.
//! For a stored result, find its common place from the bypass write.
use super::*;
use crate::steps::history::Logical;
use rustc_hir::BinOpKind::{And, Or};
use rustc_middle::mir::{self, Operand, Rvalue, StatementKind};
use std::collections::BTreeSet;

pub(in crate::steps::replay) enum Finish {
    Not(Site, Option<usize>),
    Right(Site),
    Both {
        left: Site,
        op: Logical,
        whole: Site,
        row: usize,
    },
}

#[derive(Clone, Copy)]
pub(super) enum Goal {
    Choice(Choice),
    Pass(Site),
}

pub(in crate::steps::replay) struct Stored {
    pub place: Local,
    pub bypass: mir::Location,
}

#[derive(Default)]
pub(in crate::steps::replay) struct Boolean {
    pub inputs: BTreeMap<Site, Vec<Finish>>,
    pub passed_by_skip: BTreeMap<Site, Site>,
    pub stored: BTreeMap<Site, Stored>,
    omitted: HashSet<hir::HirId>,
}

pub(super) fn order(e: &hir::Expr<'_>) -> BytePos {
    match e.kind {
        E::Binary(op, ..) => op.span.hi(),
        E::If(..) if e.span.from_expansion() => e.span.source_callsite().hi(),
        E::If(test, ..) | E::Match(test, ..) => test.span.hi(),
        _ => unreachable!(),
    }
}

impl Boolean {
    pub(super) fn calculated(&self, id: hir::HirId) -> bool {
        !self.omitted.contains(&id)
    }

    // Walk only the selected test expression, outermost first. An
    // ordinary if's initial negations have always been part of its
    // dispatch. Every other negation is a calculation in the account.
    pub(super) fn test<'tcx>(
        &mut self,
        file: &File,
        types: &rustc_middle::ty::TypeckResults<'tcx>,
        mut e: &'tcx hir::Expr<'tcx>,
        goal: Goal,
        mut first: bool,
        mut leading: bool,
        via: &[Choice],
        switch: Option<bool>,
    ) -> Check<()> {
        let key = match goal {
            Goal::Choice(c) => c.test,
            Goal::Pass(site) => site,
        };
        let mut steps = Vec::new();
        loop {
            if !types.expr_ty(e).is_bool()
                || types.type_dependent_def_id(e.hir_id).is_some()
                    && matches!(
                        e.kind,
                        E::Unary(hir::UnOp::Not, _)
                            | E::Binary(hir::BinOp { node: And | Or, .. }, ..)
                    )
            {
                return Err(Error::Choices);
            }
            match e.kind {
                E::Unary(hir::UnOp::Not, inner) => {
                    if !self.omitted.insert(e.hir_id) {
                        return Err(Error::Choices);
                    }
                    if !leading {
                        let row = match inner.kind {
                            E::Block(b, _) => Some(site(file, b.span)?.last),
                            E::Lit(_) => Some(token(file, inner.span, false)?.first),
                            _ => None,
                        };
                        steps.push(Finish::Not(site(file, e.span)?, row));
                    }
                    first = !first;
                    e = inner;
                }
                E::Binary(op, _, right) if matches!(op.node, And | Or) => {
                    leading = false;
                    let at = site(file, op.span)?;
                    let Some(earlier) = via.iter().find(|c| c.test == at) else {
                        let op = if op.node == And {
                            Logical::And
                        } else {
                            Logical::Or
                        };
                        if !matches!(goal, Goal::Pass(_)) || op.continues() != first {
                            return Err(Error::Choices);
                        }
                        let span = crate::steps::replay::construction::without_groups(file, e)?;
                        steps.push(Finish::Both {
                            left: at,
                            op,
                            whole: site(file, e.span)?,
                            row: site(file, span)?.last,
                        });
                        e = right;
                        continue;
                    };
                    steps.push(Finish::Right(at));
                    if earlier.arm == 1 {
                        let bypass = op.node == Or;
                        match goal {
                            Goal::Choice(c)
                                if c.determined && c.arm == usize::from(first != bypass) =>
                            {
                                ()
                            }
                            Goal::Pass(_)
                                if first == bypass
                                    && self.passed_by_skip.insert(at, key).is_none() =>
                            {
                                ()
                            }
                            _ => return Err(Error::Choices),
                        }
                        break;
                    }
                    e = right;
                }
                _ => {
                    if matches!(goal,Goal::Choice(c) if c.determined) || switch != Some(first) {
                        return Err(Error::Choices);
                    }
                    break;
                }
            }
        }
        steps.reverse();
        if self.inputs.insert(key, steps).is_some() {
            return Err(Error::Choices);
        }
        Ok(())
    }

    pub(super) fn stores(
        &mut self,
        file: &File,
        body: &Body<'_>,
        tests: &VecDeque<(Choice, Fork)>,
    ) -> Check<()> {
        let direct: BTreeSet<_> = self
            .inputs
            .values()
            .flatten()
            .filter_map(|s| match s {
                Finish::Right(token) => Some(*token),
                Finish::Not(..) | Finish::Both { .. } => None,
            })
            .collect();
        let mut due = BTreeMap::new();
        for (_, f) in tests {
            if let Label::Right(op) = f.arms[0].label {
                if !direct.contains(&f.test) {
                    if due.insert(f.extent, (f.test, op)).is_some() {
                        return Err(Error::Choices);
                    }
                }
            }
        }
        if due.is_empty() {
            return Ok(());
        }
        for (block, bb) in body.basic_blocks.iter_enumerated() {
            if bb.is_cleanup {
                continue;
            }
            for (statement_index, s) in bb.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &s.kind else {
                    continue;
                };
                let Rvalue::Use(Operand::Constant(c)) = &a.1 else {
                    continue;
                };
                if !c.const_.ty().is_bool() || s.source_info.span.from_expansion() {
                    continue;
                }
                let outer = site(file, s.source_info.span)?;
                let Some(&(key, op)) = due.get(&outer) else {
                    continue;
                };
                let bits = c.const_.try_to_scalar_int().ok_or(Error::Operand)?;
                let place = a.0.as_local().ok_or(Error::Destination)?;
                if bits.to_bits(bits.size()) != u128::from(op == Logical::Or)
                    || !body.local_decls[place].ty.is_bool()
                    || self
                        .stored
                        .insert(
                            key,
                            Stored {
                                place,
                                bypass: mir::Location {
                                    block,
                                    statement_index,
                                },
                            },
                        )
                        .is_some()
                {
                    return Err(Error::Operand);
                }
            }
        }
        if self.stored.len() != due.len() {
            return Err(Error::Destination);
        }
        Ok(())
    }
}
