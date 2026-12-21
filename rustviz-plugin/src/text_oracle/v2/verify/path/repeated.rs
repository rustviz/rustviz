//! Print a test once when the selected path tested the very same
//! immutable Boolean twice. Keep both choices in the proof.
use super::*;
use rustc_hir::{def::Res, HirId, QPath};

struct Inputs {
    spans: [Span; 2],
    bindings: [Vec<HirId>; 2],
}

impl<'v> Visitor<'v> for Inputs {
    fn visit_expr(&mut self, e: &'v Expr<'v>) {
        if let ExprKind::Path(QPath::Resolved(None, path)) = e.kind {
            if let Res::Local(id) = path.res {
                for (span, hits) in self.spans.iter().zip(&mut self.bindings) {
                    if e.span.source_equal(*span) && !e.span.from_expansion() {
                        hits.push(id);
                    }
                }
            }
        }
        intravisit::walk_expr(self, e);
    }
}

impl Compiler<'_, '_> {
    fn same_test(&self, p: &Proven) -> Option<(Local, bool)> {
        let Cue::All(terms) = p.cue()? else {
            return None;
        };
        let [(a, b, first), (x, y, last)] = terms.as_slice() else {
            return None;
        };
        let Cue::Boolean { tested, value } = first else {
            return None;
        };
        if first != last || !tested.id.projection.is_empty() {
            return None;
        }
        let l = tested.id.local;
        let decl = &self.mir.local_decls[l];
        if decl.mutability.is_mut()
            || !decl.ty.is_bool()
            || self.exposed.contains(&l)
            || self.shadowed.contains(&l)
            || decl.source_info.span.from_expansion()
        {
            return None;
        }
        let (s, t) = p.arm?;
        let required = self.prerequisites(s)?;
        let [(u, v)] = required.as_slice() else {
            return None;
        };
        let (u, v) = (*u, *v);
        if *a != format!("{u:?}")
            || *b != format!("{v:?}")
            || *x != format!("{s:?}")
            || *y != format!("{t:?}")
            || self.single_cue(u, v)?.ne(first)
            || self.single_cue(s, t)?.ne(last)
            || !v.dominates(s, self.mir.basic_blocks.dominators())
        {
            return None;
        }
        // An argument does not get a new value on a back edge. For
        // a local, rule out reentry to its initialization between reads.
        if !self.mir.args_iter().any(|q| q == l) {
            let &[def] = self.definitions.get(&l)?.as_slice() else {
                return None;
            };
            if !def.dominates(u, self.mir.basic_blocks.dominators())
                || self.straight(v, s).is_none()
            {
                return None;
            }
        }
        let mut inputs = Inputs {
            spans: [u, s].map(|test| self.mir.source_info(test).span),
            bindings: Default::default(),
        };
        if inputs
            .spans
            .iter()
            .any(|s| s.is_dummy() || s.from_expansion())
            || inputs.spans[0].source_equal(inputs.spans[1])
        {
            return None;
        }
        let body = self
            .tcx
            .hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?;
        inputs.visit_expr(body.value);
        let [earlier, later] = &inputs.bindings;
        let &[id] = earlier.as_slice() else {
            return None;
        };
        (later.as_slice() == [id] && decl.source_info.span.contains(self.tcx.hir_span(id)))
            .then_some((l, *value))
    }

    pub(in super::super) fn repeated_tests(&self, out: &mut [Proven]) {
        for p in out {
            if let Some((local, value)) = self.same_test(p) {
                p.execution.repeated_test = true;
                p.evidence.push_str(&format!(
                    "; both tests select {value} for the same immutable HIR binding {local:?}"
                ));
            }
        }
    }
}
