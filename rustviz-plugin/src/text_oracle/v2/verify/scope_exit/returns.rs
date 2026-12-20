//! A StorageDead on a shared return tail need not mean the name was
//! ever bound. Classify *each* incoming return-place write. A return
//! inside the HIR initializer precedes the binding. A later return must
//! be in the debug scope of this exact local, even if it has since moved.
use super::*;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
};
use rustc_span::Span;

type Exit = (usize, bool, Location);

pub(in super::super::super) enum BoundReturns {
    // Only the earlier arrivals get the leading qualifier. Each
    // remaining return belongs to the second, independent clause.
    Later(Vec<Exit>),
    // A line cannot distinguish two exits on the same row.
    DuringOrAfter,
    // A long list of lines can exceed the caption budget even with
    // one shared heading. Keep every write for the proof log.
    ByStage(Vec<Exit>),
}

struct Initializer {
    pattern: Span,
    matches: Vec<Span>,
}

impl<'tcx> Visitor<'tcx> for Initializer {
    fn visit_stmt(&mut self, stmt: &'tcx hir::Stmt<'tcx>) {
        if let hir::StmtKind::Let(l) = stmt.kind {
            if let Some(init) = l.init {
                if l.pat.span.source_equal(self.pattern) && !stmt.span.from_expansion() {
                    self.matches.push(init.span.source_callsite());
                }
            }
        }
        intravisit::walk_stmt(self, stmt);
    }
}

fn within(mir: &Body<'_>, mut scope: SourceScope, binding: SourceScope) -> bool {
    loop {
        if scope == binding {
            return true;
        }
        let Some(parent) = mir.source_scopes[scope].parent_scope else {
            return false;
        };
        scope = parent;
    }
}

// The existing retiring_sites proof covers every incoming normal path
// and already excludes any intervening initialization. Keep individual
// MIR witnesses. Row numbers are for display and ambiguity checks only.
pub(in super::super) fn partition(
    tcx: TyCtxt<'_>,
    mir: &Body<'_>,
    local: Local,
    exits: &[Exit],
) -> Option<(Vec<Exit>, Vec<Exit>)> {
    let LocalInfo::User(BindingForm::Var(var)) = mir.local_decls[local].local_info() else {
        return None;
    };
    let mut debug = mir.var_debug_info.iter().filter(
        |d| matches!(d.value, VarDebugInfoContents::Place(p) if p.as_local() == Some(local)),
    );
    let d = debug.next()?;
    if debug.next().is_some()
        || var.pat_span.is_dummy()
        || var.pat_span.from_expansion()
        || !var.pat_span.contains(d.source_info.span)
    {
        return None;
    }
    let mut lets = Initializer {
        pattern: var.pat_span,
        matches: Vec::new(),
    };
    lets.visit_body(tcx.hir_maybe_body_owned_by(mir.source.def_id().as_local()?)?);
    let &[init] = lets.matches.as_slice() else {
        return None;
    };
    let mut before = Vec::new();
    let mut bound = Vec::new();
    for &site @ (_, _, at) in exits {
        let info = mir.source_info(at);
        let span = info.span.source_callsite();
        if span.is_dummy() || init.is_dummy() {
            return None;
        }
        match (
            init.contains(span),
            within(mir, info.scope, d.source_info.scope),
        ) {
            (true, false) => before.push(site),
            (false, true) => bound.push(site),
            _ => return None,
        }
    }
    (!before.is_empty()).then_some((before, bound))
}

pub(super) fn separate(
    tcx: TyCtxt<'_>,
    owners: &BTreeMap<u32, rustc_hir::def_id::LocalDefId>,
    p: &mut Proven,
) {
    let Fact::StorageEnd {
        place,
        initialized,
        parameter: false,
    } = p.fact()
    else {
        return;
    };
    // A notice on the exit expression itself already points at the
    // interrupted initializer. At a shared closing brace make the
    // distinction explicit, even when there is only a single return.
    let before_only = *initialized == Some(false);
    if *initialized == Some(true)
        || p.execution.early_exits.is_empty()
        || (before_only && p.execution.on_exit_row)
        || (!before_only && p.execution.early_exits.len() < 2)
        || !place.id.projection.is_empty()
        || p.execution.phrase.is_some()
        || p.execution.jump.is_some()
        || p.execution.poll.is_some()
        || p.capture.is_some()
        || p.expansion.is_some()
        || (!before_only && (p.cue.is_some() || p.arm().is_some()))
    {
        return;
    }
    let Some(&id) = owners.get(&p.domain.body.def_index()) else {
        return;
    };
    let mir = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
    let Some((before, bound)) = partition(tcx, mir, place.id.local, &p.execution.early_exits)
    else {
        return;
    };
    let same_row = before.iter().any(|a| bound.iter().any(|b| a.0 == b.0));
    let evidence =
        format!("; HIR initializer before binding {before:?}, inside binding scope {bound:?}");
    let fits = |p: &Proven| {
        let (full, brief) = templates::render(p);
        [full, brief]
            .iter()
            .all(|s| s.split_whitespace().count() <= 25)
    };
    if before_only {
        if bound.is_empty() {
            p.execution.skipped_binding = true;
            if fits(p) {
                p.evidence.push_str(&format!(
                    "; returns in HIR initializer before the binding {before:?}"
                ));
            } else {
                p.execution.skipped_binding = false;
            }
        }
        return;
    }
    if bound.is_empty() {
        return;
    }
    if !same_row {
        let all = std::mem::replace(&mut p.execution.early_exits, before);
        p.execution.bound_returns = Some(Box::new(BoundReturns::Later(bound)));
        if fits(p) {
            p.evidence.push_str(&evidence);
            return;
        }
        p.execution.early_exits = all;
    }
    p.execution.bound_returns = Some(Box::new(BoundReturns::DuringOrAfter));
    if fits(p) {
        p.evidence.push_str(&evidence);
        return;
    }
    let all = std::mem::take(&mut p.execution.early_exits);
    p.execution.bound_returns = Some(Box::new(BoundReturns::ByStage(all)));
    if templates::prefix(p).is_none() && fits(p) {
        p.evidence.push_str(&evidence);
    } else if let Some(summary) = p.execution.bound_returns.take() {
        if let BoundReturns::ByStage(all) = *summary {
            p.execution.early_exits = all;
        }
    }
}
