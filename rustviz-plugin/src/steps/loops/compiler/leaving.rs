//! Identify the construction edge for each continue and the
//! unit write followed by that edge for each bare break.
use super::*;
use mir::Location;

impl Program {
    pub(super) fn validate_jumps(
        &mut self,
        file: &File,
        def: LocalDefId,
        b: &Body<'_>,
    ) -> Result<()> {
        let crossings = construction::recover(def, b)?;
        // Count reachable, original transfers before looking for
        // any instruction to pay them. A second break after an
        // unconditional jump can exist in HIR but not on a walk.
        let tokens: BTreeSet<_> = self
            .syntax
            .breaks
            .iter()
            .map(|s| (s.start, s.end))
            .collect();
        ensure!(tokens.len() == self.syntax.breaks.len(), "ambiguous jump");
        let mut unpaid: BTreeSet<_> = crossings
            .after
            .values()
            .flatten()
            .filter_map(|edge| file.original_site(edge.span))
            .map(|site| (site.start, site.end))
            .filter(|token| tokens.contains(token))
            .collect();
        let mut seen = BTreeSet::new();
        for (&edge, labels) in &crossings.after {
            // A later candidate also has an imaginary incoming
            // edge from the previous pattern. Only its real
            // selection is an occurrence in an ordinary walk.
            if edge.1 != 0 && matches!(b[edge.0.block].terminator().kind, T::FalseEdge { .. }) {
                continue;
            }
            for info in labels {
                let Some(site) = file
                    .original_site(info.span)
                    .filter(|t| self.syntax.continues.contains(t))
                else {
                    continue;
                };
                ensure!(
                    seen.insert((site.start, site.end))
                        && self.continues.insert(edge, site).is_none(),
                    "ambiguous continue"
                );
            }
            if crossings.direct.contains(&edge) {
                let last = labels.last().context("missing final edge")?;
                ensure!(
                    !self.syntax.continues.is_empty()
                        && (last.span.is_dummy()
                            || self
                                .continues
                                .get(&edge)
                                .copied()
                                .is_some_and(|at| Some(at) == file.original_site(last.span))),
                    "wrong return to header"
                );
            }
        }
        let mut destination = None;
        for &block in b.basic_blocks.reverse_postorder() {
            let row = &b[block];
            for (statement_index, s) in row.statements.iter().enumerate() {
                let loc = Location {
                    block,
                    statement_index,
                };
                let span = s.source_info.span;
                let generated = self
                    .items
                    .as_ref()
                    .map_or_else(|| self.generated(span), |it| it.exhausted == loc);
                let origin = file.site(span);
                let written = !span.from_expansion()
                    && origin.is_some_and(|t| self.syntax.breaks.contains(&t));
                if !(generated || written) {
                    continue;
                }
                let S::Assign(a) = &s.kind else { continue };
                ensure!(
                    !row.is_cleanup
                        && matches!(&a.1,Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit()),
                    "break effect"
                );
                let dst = a.0.as_local().context("break destination")?;
                let decl = &b.local_decls[dst];
                ensure!(
                    decl.ty.is_unit()
                        && (dst == mir::RETURN_PLACE
                            || (dst.index() > b.arg_count
                                && !decl.is_user_variable()
                                && file.site(decl.source_info.span)
                                    == Some(self.syntax.expression)))
                        && *destination.get_or_insert(dst) == dst,
                    "different break destinations"
                );
                ensure!(
                    crossings.after.get(&(loc, 0)).and_then(|v| v.first()) == Some(&s.source_info),
                    "missing transfer at {loc:?}"
                );
                if written {
                    let at = origin.context("missing break token")?;
                    ensure!(
                        unpaid.remove(&(at.start, at.end)) && self.jumps.insert(loc, at).is_none(),
                        "duplicate break"
                    );
                }
            }
        }
        ensure!(unpaid.is_empty(), "unpaid break edge");
        self.crossings = crossings;
        Ok(())
    }

    pub(in crate::steps) fn direct(&self, key: (Location, usize)) -> bool {
        self.crossings.direct.contains(&key)
    }

    pub(in crate::steps) fn passing(
        &self,
        loc: Location,
        edge: usize,
    ) -> impl Iterator<Item = mir::SourceInfo> + '_ {
        self.crossings
            .after
            .get(&(loc, edge))
            .into_iter()
            .flatten()
            .copied()
    }
}

// Each conversion out of ! needs an actual destination for the
// operand. In a loop with a bare exit these are private mutable
// locals. Neither a jump nor its diverging block opens storage.
// lowered::size independently rejects *any* use or marker for
// these locals. Include the generated while exit in the census.
pub(super) fn conversions(
    tcx: TyCtxt<'_>,
    def: LocalDefId,
    body: &Body<'_>,
    diverging: Option<(&File, &Syntax)>,
) -> Result<()> {
    use rustc_hir::{
        self as hir,
        intravisit::{self, Visitor},
    };
    use rustc_middle::ty::adjustment::Adjust;
    #[derive(Default)]
    struct Expressions<'t>(Vec<&'t hir::Expr<'t>>);
    impl<'t> Visitor<'t> for Expressions<'t> {
        fn visit_expr(&mut self, x: &'t hir::Expr<'t>) {
            self.0.push(x);
            intravisit::walk_expr(self, x);
        }
    }
    let mut expressions = Expressions::default();
    expressions.visit_expr(tcx.hir_body_owned_by(def).value);
    let types = tcx.typeck(def);
    // The surrounding block or loop of a diverging plain loop
    // is charged, including any live discard, in forever::storage.
    let inner = |span| {
        diverging.is_none_or(|(file, s)| file.site(span).is_some_and(|site| s.in_body(site.start)))
    };
    let mut declared = body
        .local_decls
        .iter_enumerated()
        .skip(1)
        .filter(|(_, d)| d.ty.is_never() && inner(d.source_info.span));
    for x in expressions.0.into_iter().filter(|x| inner(x.span)) {
        for a in types.expr_adjustments(x) {
            if !matches!(a.kind, Adjust::NeverToAny) {
                continue;
            }
            ensure!(
                types.expr_ty(x).is_never() && (a.target.is_unit() || a.target.is_never()),
                "unexpected never conversion"
            );
            let (l, d) = declared.next().context("missing conversion temporary")?;
            ensure!(
                !d.is_user_variable()
                    && l.index() > body.arg_count
                    && d.mutability.is_mut()
                    && d.source_info.span == x.span,
                "wrong destination for conversion at {:?}",
                x.span
            );
        }
    }
    ensure!(declared.next().is_none(), "extra conversion temporary");
    Ok(())
}

#[test]
fn the_conversion_needs_the_right_scope() {
    use crate::steps::{compiler_test::with_compiler, read as records};
    with_compiler("87/leaving", |tcx, mut file| {
        let rows = records(tcx, &mut file);
        let r = rows.iter().find(|r| r.name == "early_exit").unwrap();
        let b = &get_body_with_borrowck_facts(tcx, r.def).body;
        conversions(tcx, r.def, b, None).unwrap();
        assert_eq!(b.local_decls.iter().filter(|d| d.ty.is_never()).count(), 3);
        let mut copy = b.clone();
        let item = copy
            .local_decls
            .iter_mut()
            .find(|d| d.ty.is_never())
            .unwrap();
        item.source_info.span = b.span;
        assert!(conversions(tcx, r.def, &copy, None).is_err());
    });
}
