//! Read a switch from its last tested operand. Each if and each
//! short-circuit operator has one such occurrence, even when an
//! earlier edge can bypass it. Pattern switches have a separate table.
use super::*;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    BinOpKind::{And, Or},
    ExprKind as E,
};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_span::BytePos;

struct Consumer {
    operand: Site,
    test: Site,
    first: bool,
}

#[derive(Default)]
pub(in crate::steps::lowered) struct Conditions {
    consumers: BTreeMap<usize, Consumer>,
    // Operator byte -> decision following its bypass, if any.
    consequence: BTreeMap<usize, Choice>,
}

#[derive(Default)]
struct Syntax<'tcx>(Vec<&'tcx hir::Expr<'tcx>>);

impl<'tcx> Visitor<'tcx> for Syntax<'tcx> {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if e.span.from_expansion() {
            crate::steps::expansion::visit_written_inputs(e, self);
            return;
        }
        if matches!(
            e.kind,
            E::If(..) | E::Unary(hir::UnOp::Not, _) | E::Binary(..)
        ) {
            self.0.push(e);
        }
        intravisit::walk_expr(self, e);
    }
}

impl Conditions {
    pub(in crate::steps::lowered) fn read(
        tcx: TyCtxt<'_>,
        id: LocalDefId,
        file: &File,
        bangs: &mut BTreeSet<BytePos>,
    ) -> Check<Self> {
        let mut terms = Syntax::default();
        terms.visit_body(tcx.hir_body_owned_by(id));
        let mut out = Self::default();
        for e in terms.0 {
            let (test, mut operand, mut first) = match e.kind {
                E::If(c, ..) if !matches!(c.kind, E::Let(_)) => (file.written(c.span)?, c, true),
                E::Binary(op, l, _) if matches!(op.node, And | Or) => {
                    (file.written(op.span)?, l, op.node == And)
                }
                E::Unary(hir::UnOp::Not, _) => {
                    // A forwarded position cannot excuse an unrelated
                    // macro bang. Pay exactly the operator's own token.
                    let mut pos = e.span.lo();
                    let text = file.snippet(file.written(e.span)?);
                    for t in tokenize(text, FrontmatterAllowed::No) {
                        if !matches!(
                            t.kind,
                            K::OpenParen
                                | K::Whitespace
                                | K::LineComment { .. }
                                | K::BlockComment { .. }
                        ) {
                            if t.kind != K::Bang || !bangs.remove(&pos) {
                                return Err((Expansion, e.span));
                            }
                            break;
                        }
                        pos = pos + BytePos(t.len);
                    }
                    continue;
                }
                _ => continue,
            };
            loop {
                match operand.kind {
                    E::Unary(hir::UnOp::Not, arg) => {
                        first = !first;
                        operand = arg;
                    }
                    E::Binary(op, _, right) if matches!(op.node, And | Or) => {
                        let skip = op.node == Or;
                        let edge = Choice {
                            test,
                            arm: usize::from(skip != first),
                            arity: 2,
                            determined: true,
                        };
                        let key = file.written(op.span)?.start;
                        if out.consequence.insert(key, edge).is_some() {
                            return Err((Branch, op.span));
                        }
                        operand = right;
                    }
                    _ => break,
                }
            }
            let operand = file.written(operand.span)?;
            if out
                .consumers
                .insert(
                    operand.start,
                    Consumer {
                        operand,
                        test,
                        first,
                    },
                )
                .is_some()
            {
                return Err((Branch, e.span));
            }
        }
        Ok(out)
    }

    pub(super) fn apply(&mut self, at: Span, switch: &mut Switch) -> Check<()> {
        if switch.matching.is_some() {
            return Ok(());
        }
        let c = self
            .consumers
            .remove(&switch.test.start)
            .ok_or((Branch, at))?;
        if c.operand != switch.test || switch.then_value() != Some(true) {
            return Err((Branch, at));
        }
        switch.test = c.test;
        if !c.first {
            switch.cases.reverse();
        }
        Ok(())
    }

    pub(super) fn complete(&self) -> bool {
        self.consumers.is_empty()
    }

    pub(super) fn follow(&self, key: &mut Vec<Choice>, mut edge: Choice) {
        key.push(edge);
        while edge.arm == 1 {
            let Some(&next) = self.consequence.get(&edge.test.start) else {
                break;
            };
            // Each next consumer ends farther out in the expression.
            debug_assert!(next.test.end > edge.test.end);
            key.push(next);
            edge = next;
        }
    }
}
#[test]
fn an_empty_arm_still_needs_the_correct_edge() {
    use crate::steps::{compiler_test, lowered, replay, values, written};
    compiler_test::with_compiler("44/which_test", |tcx, file| {
        for (name, expected) in [("empty", &[false][..]), ("either", &[true, false][..])] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let h = values::evaluate(&f).unwrap();
            let mut p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut decisions: Vec<_> = p.switches.values_mut().collect();
            decisions.sort_by_key(|s| s.test.start);
            assert_eq!(
                decisions
                    .iter()
                    .map(|s| s.then_value().unwrap())
                    .collect::<Vec<_>>(),
                expected
            );
            decisions[0].cases.reverse();
            assert!(matches!(
                replay::check(tcx, &file, def, &f, &h, &p),
                Err(replay::Error::Choices)
            ));
        }
    });
}
