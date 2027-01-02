//! Start with the two destinations of a test. At a check only
//! one reaches the next statement. Recover the actual tested leaves
//! and their required polarities from HIR, including all nested !.
use super::*;
use crate::steps::{history::History, replay::Proof};

#[derive(Default)]
pub(super) struct Checks {
    pub assertions: BTreeSet<Site>,
    pub both: BTreeMap<Site, Operator>,
    leaves: Vec<(Site, Site, bool)>,
}

impl Checks {
    pub(super) fn read(
        tcx: TyCtxt<'_>,
        syntax: &Expressions<'_>,
        proof: &Proof,
        locate: &dyn Fn(Span) -> Option<Site>,
    ) -> Result<Self> {
        let mut result = Self::default();
        for &e in &syntax.0 {
            if !e.span.from_expansion() {
                continue;
            }
            let expansion = e.span.ctxt().outer_expn_data();
            let Some(def) = expansion.macro_def_id else {
                continue;
            };
            if !tcx.is_diagnostic_item(rustc_span::Symbol::intern("assert_macro"), def) {
                continue;
            }
            let site = locate(expansion.call_site).context("unwritten assertion")?;
            if !super::super::entered(&proof.observed, site) {
                continue;
            }
            let E::If(negative, _, None) = e.kind else {
                bail!("unexpected assertion")
            };
            let E::Unary(hir::UnOp::Not, test) = negative.kind else {
                bail!("missing negative test")
            };
            ensure!(
                negative.span.ctxt() == e.span.ctxt()
                    && !test.span.from_expansion()
                    && result.assertions.insert(site),
                "different assertion entry"
            );
            result.require(test, true, site, &proof.observed, locate)?;
        }
        // A leaf may enclose an entire nested assertion in a block.
        // Such an inner check finishes before its containing test.
        result
            .leaves
            .sort_by_key(|(_, term, _)| (term.end, std::cmp::Reverse(term.start)));
        ensure!(
            result.leaves == proof.checks,
            "wrong operand or continuation at assertion"
        );
        Ok(result)
    }

    fn require(
        &mut self,
        e: &hir::Expr<'_>,
        yes: bool,
        outer: Site,
        h: &History,
        locate: &dyn Fn(Span) -> Option<Site>,
    ) -> Result<()> {
        use hir::BinOpKind as B;
        let at = locate(e.span).context("unwritten condition")?;
        ensure!(
            outer.start < at.start && at.end < outer.end,
            "escaped condition"
        );
        match e.kind {
            E::Unary(hir::UnOp::Not, x) => self.require(x, !yes, outer, h, locate)?,
            E::Binary(op, l, r) if matches!(op.node, B::And | B::Or) => {
                let sign = locate(op.span).context("missing operator")?;
                let operation = if op.node == B::And {
                    Logical::And
                } else {
                    Logical::Or
                };
                if yes == (op.node == B::And) {
                    ensure!(
                        self.both
                            .insert(at, Operator::Both(operation, sign))
                            .is_none(),
                        "duplicate required operands"
                    );
                    self.require(l, yes, outer, h, locate)?;
                    self.require(r, yes, outer, h, locate)?;
                } else {
                    let turn = h
                        .turns
                        .iter()
                        .find(|t| t.fork.extent == at)
                        .context("missing optional operand")?;
                    ensure!(turn.fork.test == sign, "other test at a check");
                    if turn.arm == 0 {
                        self.require(r, yes, outer, h, locate)?;
                    }
                }
            }
            _ => self.leaves.push((outer, at, yes)),
        }
        Ok(())
    }
}
