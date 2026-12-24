//! Complete the annotations of written identifiers after all of this
//! drawing's bodies have registered their columns. A path and a binding
//! meet by HirId. Two static RAPs meet by the item's DefId. Neither the
//! spelling nor the presentation subscript is a lookup key.
use super::*;
use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;

type Token = (usize, usize, usize);

#[derive(Default)]
pub(crate) struct Occurrences {
    uses: BTreeMap<Token, Option<HirId>>,
    bindings: HashMap<HirId, Option<u64>>,
    definitions: HashMap<DefId, u64>,
    statics: HashMap<u64, DefId>,
}

struct Collect<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    text: &'a Source,
    cols: &'a BodyColumnIndex,
    dead: &'a HashSet<HirId>,
    out: &'a mut Occurrences,
}

impl Collect<'_, '_> {
    fn record(&mut self, id: HirId, ident: rustc_span::Ident) -> Option<()> {
        let span = ident.span;
        if span.from_expansion() || span.is_dummy() || span.is_empty() {
            return None;
        }
        let (line,a,z)=self.text.range(span)?;
        let source=self.text.lines.get(&line)?;
        let sm = self.tcx.sess.source_map();
        let written = source.get(a..z)?;
        if written.strip_prefix("r#").unwrap_or(written) != ident.name.as_str()
            || sm.span_to_snippet(span).ok()? != written
        {
            return None;
        }
        self.out
            .uses
            .entry((line, a, z))
            .and_modify(|x| {
                if *x != Some(id) {
                    *x = None
                }
            })
            .or_insert(Some(id));
        if let Some((hash, _)) = self.cols.binding(id) {
            let resolved = Some(hash);
            self.out
                .bindings
                .entry(id)
                .and_modify(|x| {
                    if *x != resolved {
                        *x = None
                    }
                })
                .or_insert(resolved);
        }
        Some(())
    }
}

impl<'tcx> Visitor<'tcx> for Collect<'_, 'tcx> {
    fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
        // A check-only path still resolves to its local. Its written
        // occurrences share the header's colour without adding events.
        if let ExprKind::Path(QPath::Resolved(None, p)) = e.kind {
            match p.res {
                Res::Local(id) if p.segments.len() == 1 => {
                    self.record(id, p.segments[0].ident);
                }
                Res::Def(DefKind::Static { .. }, def) if !self.dead.contains(&e.hir_id) => {
                    if let Some(&hash) = self.cols.by_static.get(&def) {
                        self.out.statics.insert(hash, def);
                    }
                }
                _ => (),
            }
        }
        // A generated expression can contain a user-written operand, in
        // particular in a for pattern, a try expression or a macro call.
        intravisit::walk_expr(self, e)
    }

    fn visit_pat(&mut self, p: &'tcx Pat<'tcx>) {
        if let PatKind::Binding(_, id, ident, _) = p.kind {
            self.record(id, ident);
        }
        intravisit::walk_pat(self, p)
    }
}

impl Occurrences {
    pub(super) fn collect<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        body: &'tcx hir::Body<'tcx>,
        text: &Source,
        cols: &BodyColumnIndex,
        dead: &HashSet<HirId>,
    ) {
        let owner = body.value.hir_id.owner.def_id;
        if crate::checker::columns::declared_static(tcx, owner).is_some() {
            if let Some(&hash) = cols.by_static.get(&owner.to_def_id()) {
                self.definitions.insert(owner.to_def_id(), hash);
            }
        }
        let mut v = Collect {
            tcx,
            text,
            cols,
            dead,
            out: self,
        };
        for arg in body.params {
            v.visit_pat(arg.pat);
        }
        v.visit_expr(body.value);
    }

    pub(crate) fn apply(
        &self,
        file:&Source,
        marked: &mut CodeLines,
        drawing: &DrawingColumns,
    ) {
        let mut proposals = BTreeMap::<usize, Vec<_>>::new();
        for (&(row, a, z), who) in &self.uses {
            let Some(id) = who else { continue };
            let Some(&Some(hash)) = self.bindings.get(id) else {
                continue;
            };
            if file.identifier((row, a, z)) && drawing.root(hash)
            {
                proposals.entry(row).or_default().push((a, z, hash));
            }
        }
        for (&row, line) in &mut marked.0 {
            for w in line.words.iter_mut().filter(|w| !w.function) {
                // Keep the complete original path (including any
                // module prefix) at exactly the original offsets.
                let declared = self.statics.get(&w.hash).and_then(|id| self.definitions.get(id));
                if let Some(&hash) = declared.filter(|&&h| drawing.contains(h)) { w.hash = hash; }
            }
            for &(from, to, hash) in proposals.get(&row).into_iter().flatten() {
                if !line.words.iter().any(|w| w.from < to && from < w.to) {
                    line.words.push(Word { from, to, hash, function: false });
                }
            }
        }
    }
}
