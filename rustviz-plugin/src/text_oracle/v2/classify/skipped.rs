//! C5 is an explicit source annotation. Never infer it from a missing
//! column, a name, or whether the verifier found a sentence.
use super::*;
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{Operand, VarDebugInfoContents, RETURN_PLACE};

#[derive(Default)]
pub(super) struct Skips {
    bindings: BTreeMap<Local, usize>,
    named: BTreeSet<Local>,
    isolated: BTreeMap<Location, Local>,
    loans: BTreeMap<usize, Local>,
    inputs: BTreeMap<Location, Local>,
}

// Only a lexer-confirmed line comment counts. A marker inside a literal,
// block comment, doc comment or macro expansion is not an annotation.
fn markers(tcx: TyCtxt<'_>, span: Span) -> BTreeSet<usize> {
    let file = tcx
        .sess
        .source_map()
        .lookup_source_file(span.source_callsite().lo());
    let Some(src) = &file.src else {
        return BTreeSet::new();
    };
    crate::utils::source_markers(src)
        .into_iter()
        .filter_map(|(line, (_, kind))| {
            matches!(kind, crate::utils::SkipKind::Skip).then_some(line)
        })
        .collect()
}

impl Skips {
    pub(super) fn collect<'tcx>(
        tcx: TyCtxt<'tcx>,
        raw: &BodyWithBorrowckFacts<'tcx>,
        uses: &Uses,
    ) -> Option<Self> {
        let mir = &raw.body;
        let lines = markers(tcx, mir.span);
        if lines.is_empty() {
            return None;
        }
        let mut result = Self::default();
        for d in &mir.var_debug_info {
            let VarDebugInfoContents::Place(place) = d.value else {
                continue;
            };
            let Some(l) = place.as_local() else { continue };
            if !d.source_info.span.from_expansion() {
                result.named.insert(l);
            }
        }
        result.named.extend(mir.args_iter());
        result.named.insert(RETURN_PLACE);
        for &local in &result.named {
            let decl = &mir.local_decls[local];
            if !decl.is_user_variable() || decl.source_info.span.from_expansion() {
                continue;
            }
            let Some(id) = decl.source_info.scope.lint_root(&mir.source_scopes) else {
                continue;
            };
            let rustc_hir::Node::Pat(pat) = tcx.hir_node(id) else {
                continue;
            };
            let rustc_hir::PatKind::Binding(_, binding, ..) = pat.kind else {
                continue;
            };
            for (_, node) in tcx.hir_parent_iter(id) {
                let rustc_hir::Node::LetStmt(stmt) = node else {
                    continue;
                };
                let mut bound = false;
                stmt.pat.each_binding(|_, id, _, _| bound |= id == binding);
                if !bound || stmt.span.from_expansion() {
                    break;
                }
                let line = tcx.sess.source_map().lookup_char_pos(stmt.span.lo()).line;
                if lines.contains(&line) {
                    result.bindings.insert(local, line);
                }
                break;
            }
        }
        if result.bindings.is_empty() {
            return None;
        }
        let mut touched = BTreeMap::<Location, BTreeSet<Local>>::new();
        for (&l, visits) in &uses.0 {
            if !result.named.contains(&l) {
                continue;
            }
            for &(at, _) in visits {
                touched.entry(at).or_default().insert(l);
            }
        }
        // Don't suppress an endpoint just because a temporary
        // separates the two visible operations. Follow the output
        // through every local use, including captures, wrappers,
        // reborrows and the destination of a call. Even a possible
        // visible holder prevents C5.
        let destination = |at: Location| {
            let data = &mir[at.block];
            if let Some(step) = data.statements.get(at.statement_index) {
                if let StatementKind::Assign(a) = &step.kind {
                    return Some(a.0.local);
                }
            } else if let TerminatorKind::Call { destination, .. } = data.terminator().kind {
                if !destination.ty(mir, tcx).ty.is_unit() {
                    return Some(destination.local);
                }
            }
            None
        };
        let visible = |at: Location| {
            let mut work: Vec<_> = destination(at).into_iter().collect();
            let mut seen = BTreeSet::new();
            while let Some(l) = work.pop() {
                if !seen.insert(l) || result.bindings.contains_key(&l) {
                    continue;
                }
                if result.named.contains(&l) {
                    return true;
                }
                if let Some(v) = uses.0.get(&l) {
                    work.extend(v.iter().filter_map(|(op, _)| destination(*op)));
                }
            }
            false
        };
        for (at, locals) in touched {
            if visible(at) {
                continue;
            }
            let Some(&l) = locals.first() else { continue };
            if !locals.iter().all(|l| result.bindings.contains_key(l)) {
                continue;
            }
            result.isolated.insert(at, l);
            if let Some(StatementKind::Assign(a)) = mir[at.block]
                .statements
                .get(at.statement_index)
                .map(|s| &s.kind)
            {
                // Transport of a reference into a format argument can
                // have an aggregate shared with other inputs. Use just
                // the definition belonging to the selected component.
                if let Rvalue::Ref(_, _, p) | Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) = a.1
                {
                    if result.bindings.contains_key(&p.local) {
                        result.inputs.insert(at, p.local);
                    }
                }
            }
        }
        for (k, (&at, loan)) in raw.borrow_set.location_map().iter().enumerate() {
            let l = loan.borrowed_place().local;
            if result.isolated.contains_key(&at) && result.bindings.contains_key(&l) {
                result.loans.insert(k, l);
            }
        }
        Some(result)
    }

    fn certificate(&self, l: Local) -> Option<Value> {
        Some(json!({"binding":l.as_u32(),"skip_line":self.bindings.get(&l)?}))
    }
    pub(super) fn consumed(&self, at: Location, local: Local) -> Option<Value> {
        (*self.isolated.get(&at)? == local).then(|| self.certificate(local))?
    }
    pub(super) fn event(&self, at: Location, e: &Value) -> Option<Value> {
        let kind = e["role"].as_str()?;
        let l = match kind {
            "Borrow" | "BorrowEnd" if e["slot"]["Loan"]["origin"] == "borrowck" => *self
                .loans
                .get(&(e["slot"]["Loan"]["loan"].as_u64()? as usize))?,
            "Drop" | "Move" | "Copy" | "Init" => *self.isolated.get(&at)?,
            _ => return None,
        };
        self.certificate(l)
    }
    pub(super) fn transfer(
        &self,
        t: &crate::facts::draw_model::transfers::Transfer,
    ) -> Option<Value> {
        let proof = &t.proof;
        let mut hidden = BTreeSet::new();
        for p in [&proof.source, &proof.selected, &proof.store]
            .into_iter()
            .flatten()
        {
            if self.named.contains(&p.local) {
                if !self.bindings.contains_key(&p.local) {
                    return None;
                }
                hidden.insert(p.local);
            }
        }
        for at in proof.definitions.iter().chain(proof.read.iter()) {
            if let Some(&l) = self.inputs.get(at) {
                hidden.insert(l);
            }
        }
        self.certificate(*hidden.first()?)
    }
}
