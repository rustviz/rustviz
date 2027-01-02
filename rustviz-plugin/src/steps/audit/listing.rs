//! Recover the editable definitions from rustc, before using the
//! proposed inventory. Several rustc byte ranges can have one path
//! and several modules can have one rustc byte range.
mod authors;
mod cost;
mod fields;
pub(super) use fields::expressions;
mod names;
mod routes;
use super::*;
use crate::steps::{facts, inputs::Identity, words::FieldLimit, Reason};
use rustc_hir::{def::DefKind, def_id::CRATE_DEF_ID, ItemKind};
use rustc_middle::ty::TyCtxt;
use rustc_span::{ExpnKind, FileName, MacroKind, Span};

// Borrowck will consume this MIR before normal publication. Retain
// a witness only for the actual compatibility instruction, naming
// its body as well as the source of the suggested drop.
#[derive(Clone, Copy)]
pub(in crate::steps) struct DropHint {
    body: rustc_hir::def_id::LocalDefId,
    span: Span,
}

impl DropHint {
    pub(in crate::steps) fn capture(
        body: rustc_hir::def_id::LocalDefId,
        s: &rustc_middle::mir::Statement<'_>,
    ) -> Option<Self> {
        use rustc_middle::mir::{BackwardIncompatibleDropReason, StatementKind};
        match s.kind {
            StatementKind::BackwardIncompatibleDropHint {
                reason: BackwardIncompatibleDropReason::Edition2024,
                ..
            } => Some(Self {
                body,
                span: s.source_info.span,
            }),
            _ => None,
        }
    }
}

pub(super) fn inspect(tcx: TyCtxt<'_>, file: &File, records: &[Record]) -> Result<()> {
    let sm = tcx.sess.source_map();
    ensure!(
        file.lines.iter().copied().eq(std::iter::once(0).chain(
            file.text
                .as_bytes()
                .iter()
                .enumerate()
                .filter_map(|(i, &b)| (b == b'\n').then_some(i + 1))
        )),
        "source line boundaries"
    );
    let selected = file.path.as_deref().map(Identity::of).transpose()?;
    let loads = match &selected {
        Some(id) => file.inputs.iter().filter(|f| *f == id).count(),
        None => 1,
    };
    ensure!(
        loads > 0 && selected == file.identity,
        "unknown source file"
    );
    let root = tcx.def_span(CRATE_DEF_ID);
    let mut first = BTreeSet::new();
    for source in sm.files().iter().filter(|s| !s.is_imported()) {
        let matches = match (&selected, &source.name) {
            (Some(path), FileName::Real(name)) => {
                name.local_path()
                    .and_then(|n| Identity::of(n).ok())
                    .as_ref()
                    == Some(path)
            }
            (None, _) => source.contains(root.lo()),
            _ => false,
        };
        if matches {
            ensure!(
                source.src.as_deref() == Some(&file.text),
                "different source contents"
            );
            first.insert(source.start_pos);
        }
    }
    ensure!(!first.is_empty(), "no selected file");
    let locate = |span: Span| {
        if span.is_dummy() {
            return None;
        }
        let source = sm.lookup_source_file(span.lo());
        if !first.contains(&source.start_pos) || !source.contains(span.hi()) {
            return None;
        }
        let start = (span.lo() - source.start_pos).0 as usize;
        let end = (span.hi() - source.start_pos).0 as usize;
        file.range(start, end)
    };
    authors::inspect(tcx, file, locate, records)?;
    names::inspect(tcx, file, locate)?;
    // Enumerate item definitions, including provided methods and
    // nested functions. A merely declared signature has no body.
    let mut entries = usize::from(locate(root).is_some());
    let mut expected = vec![];
    let mut headings = BTreeSet::new();
    let mut duplicate = false;
    for def in tcx.hir_crate_items(()).definitions() {
        match tcx.def_kind(def) {
            DefKind::Mod if def != CRATE_DEF_ID => {
                if let rustc_hir::Node::Item(item) = tcx.hir_node_by_def_id(def) {
                    if let ItemKind::Mod(_, m) = item.kind {
                        if locate(item.span).is_none() && locate(m.spans.inner_span).is_some() {
                            entries += 1;
                        }
                    }
                }
                continue;
            }
            DefKind::Fn | DefKind::AssocFn if tcx.hir_maybe_body_owned_by(def).is_some() => {}
            _ => continue,
        }
        let span = tcx.def_span(def);
        let Some(top) = locate(span.source_callsite()) else {
            continue;
        };
        let written = match tcx.expn_that_defined(def.to_def_id()).expn_data().kind {
            ExpnKind::Macro(MacroKind::Derive, _) => continue,
            ExpnKind::Root => true,
            _ => false,
        };
        if written && !headings.insert(top.start) {
            duplicate = true;
        }
        expected.push((top, def, written));
    }
    let changed = !code::visible_text(&file.text).eq(file.text.chars());
    let repeated = loads > 1 || first.len() > 1 || entries > 1 || duplicate;
    expected.sort_by_key(|(s, d, _)| (s.start, d.local_def_index.as_u32()));
    ensure!(
        expected.len() == records.len(),
        "wrong number of compiled functions"
    );
    for ((top, def, written), r) in expected.into_iter().zip(records) {
        ensure!(
            r.def == def
                && r.owner == def.local_def_index.as_u32()
                && r.name == tcx.def_path_str(def)
                && r.heading == top,
            "wrong definition or source interval"
        );
        cost::inspect(tcx, file, r, &locate).with_context(|| format!("limits for {}", r.name))?;
        roles::inspect(tcx, r)?;
        choices::inspect(tcx, file, r, &locate)?;
        field_exclusion(tcx, r, &locate)?;
        fields::inspect(tcx, file, r, locate).with_context(|| format!("inputs for {}", r.name))?;
        if let Ok(f) = &r.written {
            // The receiver is the only binding written with an
            // unescaped reserved name. Check the actual first pattern,
            // including the explicit self: &Self form.
            let receiver = if let rustc_hir::Node::ImplItem(_) = tcx.hir_node_by_def_id(def) {
                tcx.hir_body_owned_by(def)
                    .params
                    .first()
                    .and_then(|p| match p.pat.kind {
                        rustc_hir::PatKind::Binding(_, _, name, _)
                            if name.name == rustc_span::kw::SelfLower =>
                        {
                            Some(name.span)
                        }
                        _ => None,
                    })
            } else {
                None
            };
            ensure!(receiver.is_none() || f.parameters > 0, "missing receiver");
            for (i, b) in f.bindings.iter().enumerate() {
                // Debug names and symbols are NFC. A leading r# is
                // required in the display only for other reserved words.
                let sym = rustc_span::Symbol::intern(&b.name);
                let reserved = rustc_span::Ident::new(sym, tcx.def_span(def)).is_reserved();
                if let (0, Some(span)) = (i, receiver) {
                    ensure!(
                        sym == rustc_span::kw::SelfLower
                            && b.spelling == "self"
                            && {
                                let p = tcx
                                    .hir_body_owned_by(def)
                                    .params
                                    .first()
                                    .context("no receiver")?;
                                let ty = tcx.typeck(def).pat_ty(p.pat);
                                crate::steps::lowered::classify(tcx, file, ty, p.pat.span)
                                    .ok()
                                    .as_ref()
                                    == Some(&b.ty)
                            }
                            && locate(span) == Some(b.token)
                            && fragment(file, b.token) == Some("self"),
                        "wrong receiver"
                    );
                } else if b.result_subject() {
                    // The expression and its abbreviation are checked
                    // together against the typed listing in fields.
                    ensure!(b.name == "()", "wrong private name");
                } else if reserved {
                    ensure!(
                        fragment(file, b.token).is_some_and(|s| s.starts_with("r#"))
                            && b.spelling.strip_prefix("r#") == Some(b.name.as_str()),
                        "reserved binding name"
                    );
                } else {
                    ensure!(b.name == b.spelling, "wrong binding name");
                }
            }
        }
        let boundary = if changed {
            Some(Reason::Substitution)
        } else if repeated {
            Some(Reason::Repeated)
        } else if !written {
            Some(Reason::Expansion)
        } else {
            // The signature span ends before the first brace.
            let span = match tcx.hir_node_by_def_id(def) {
                rustc_hir::Node::Item(item) => item.span,
                rustc_hir::Node::ImplItem(item) => item.span,
                rustc_hir::Node::TraitItem(item) => item.span,
                _ => bail!("missing item"),
            };
            ensure!(
                span.contains(tcx.hir_body_owned_by(def).value.span),
                "function span does not cover body"
            );
            let root = tcx.typeck_root_def_id_local(def);
            if let Some(proof) = facts::evidence(root) {
                let at = locate(proof.span.source_callsite());
                ensure!(
                    tcx.typeck_root_def_id_local(proof.body) == root
                        && r.written.as_ref().is_err_and(|e| e.site == at)
                        && r.lowered.as_ref().is_err_and(|e| e.site == at),
                    "drop hint for another body or location"
                );
                Some(Reason::DropHint)
            } else {
                None
            }
        };
        let expected_obstacle =
            if boundary.is_none() && matches!(r.decision, Decision::Outside | Decision::Inside) {
                barriers::find(tcx, file, def, &locate)
            } else {
                None
            };
        ensure!(
            r.obstacle == expected_obstacle
                && (r.obstacle.is_none() || r.decision == Decision::Outside),
            "wrong obstacle for {} (expected {:?})",
            r.name,
            expected_obstacle
        );
        if let Some(why) = boundary {
            ensure!(
                r.decision == Decision::Outside
                    && r.written.as_ref().is_err_and(|e| e.reason == why)
                    && r.lowered.as_ref().is_err_and(|e| e.reason == why),
                "no unique, faithful input"
            );
        } else {
            ensure!(
                !r.written.as_ref().is_err_and(|e| matches!(
                    e.reason,
                    Reason::Repeated | Reason::Substitution | Reason::DropHint
                )),
                "unjustified exclusion"
            );
        }
    }
    Ok(())
}

// The addresses of all homonyms in the excerpt must be recovered
// before grouping the refusals. Keep the inventory's raw name.
pub(super) fn notices(file: &Listing, records: &[Record]) -> BTreeMap<u32, String> {
    let mut groups = BTreeMap::<&str, Vec<&Record>>::new();
    for r in records {
        groups.entry(&r.name).or_default().push(r);
    }
    let mut names = BTreeMap::new();
    for (path, group) in groups.into_iter().filter(|(_, g)| g.len() > 1) {
        for (i, r) in group.iter().enumerate() {
            let physical = file.lines.partition_point(|&b| b <= r.heading.start);
            let previous = i > 0 && group[i - 1].heading.first == physical;
            let next = group
                .get(i + 1)
                .is_some_and(|s| s.heading.first == physical);
            let title = if previous || next {
                let prefix = &file.text[file.lines[physical - 1]..r.heading.start];
                let j = 1 + prefix.chars().map(char::len_utf16).sum::<usize>();
                format!("{path} (L{physical}, C{j})")
            } else {
                format!("{path} (L{physical})")
            };
            names.insert(r.owner, title);
        }
    }
    names
}

// A refusal to open a product needs an actual selector or pattern.
fn field_exclusion(
    tcx: TyCtxt<'_>,
    r: &Record,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    use rustc_hir::{
        self as hir,
        intravisit::{self, Visitor},
        ExprKind as E,
    };
    let Err(e) = &r.written else { return Ok(()) };
    if !matches!(
        e.reason,
        Reason::FieldUse(_) | Reason::SelectionLimit(_) | Reason::MembersLimit(_)
    ) {
        return Ok(());
    }
    struct Find<'a, 'tcx> {
        tcx: TyCtxt<'tcx>,
        types: &'tcx rustc_middle::ty::TypeckResults<'tcx>,
        locate: &'a dyn Fn(Span) -> Option<Site>,
        site: Site,
        reason: Reason,
        found: bool,
    }
    impl Find<'_, '_> {
        fn at(&self, e: &hir::Expr<'_>) -> bool {
            !e.span.from_expansion() && (self.locate)(e.span) == Some(self.site)
        }
        fn field(&self, why: FieldLimit, e: &hir::Expr<'_>) -> bool {
            use FieldLimit::*;
            match (why, e.kind) {
                (Update, E::Struct(_, _, hir::StructTailExpr::Base(_))) => self.at(e),
                (_, E::Field(base, _)) if self.at(e) => match why {
                    Packed => {
                        matches!(self.types.expr_ty_adjusted(base).kind(), rustc_middle::ty::Adt(d,_) if d.repr().packed())
                    }
                    Through => {
                        use rustc_middle::ty::{
                            self,
                            adjustment::{Adjust, Adjustment, DerefAdjustKind},
                        };
                        let reference = |p: &hir::Expr<'_>| {
                            matches!(p.kind,E::Path(hir::QPath::Resolved(None,path)) if matches!(path.res, hir::def::Res::Local(_)))
                                && matches!(self.types.expr_ty(p).kind(), ty::Ref(..))
                        };
                        match (base.kind, self.types.expr_adjustments(base)) {
                            (E::Unary(hir::UnOp::Deref, ptr), []) => {
                                !reference(ptr)
                                    || self.types.type_dependent_def_id(base.hir_id).is_some()
                                    || !self.types.expr_adjustments(ptr).is_empty()
                            }
                            (
                                _,
                                [Adjustment {
                                    kind: Adjust::Deref(DerefAdjustKind::Builtin),
                                    ..
                                }],
                            ) => !reference(base),
                            (E::Unary(hir::UnOp::Deref, _), _) => true,
                            (_, steps) => steps.iter().any(|a| matches!(a.kind, Adjust::Deref(_))),
                        }
                    }
                    Temporary => {
                        matches!(
                            base.kind,
                            E::Call(..) | E::MethodCall(..) | E::Struct(..) | E::Tup(..)
                        )
                    }
                    Base => {
                        !matches!(base.kind,E::Path(hir::QPath::Resolved(_,p)) if matches!(p.res, hir::def::Res::Local(_)))
                    }
                    _ => false,
                },
                _ => false,
            }
        }
    }
    impl<'tcx> Visitor<'tcx> for Find<'_, 'tcx> {
        fn visit_pat(&mut self, p: &'tcx hir::Pat<'tcx>) {
            if self.found {
                return;
            }
            if !p.span.from_expansion() && (self.locate)(p.span) == Some(self.site) {
                self.found = match self.reason {
                    Reason::MembersLimit(measured) => {
                        let hir::PatKind::Binding(_, _, ident, _) = p.kind else {
                            return;
                        };
                        fields::over_budget(
                            self.tcx,
                            self.types.pat_ty(p),
                            ident.name.as_str().len(),
                        ) == Some(measured)
                    }
                    Reason::FieldUse(FieldLimit::Pattern) => {
                        matches!(p.kind, hir::PatKind::Struct(..))
                    }
                    Reason::FieldUse(FieldLimit::Reference) => {
                        use rustc_middle::ty;
                        matches!(
                            *self.types.pat_ty(p).peel_refs().kind(),
                            ty::Adt(def, args) if def.is_struct() && def.did().is_local()
                                && def.all_fields().take(crate::steps::whole::GRAPH)
                                    .any(|f| matches!(f.ty(self.tcx, args).kind(), ty::Ref(..)))
                        )
                    }
                    _ => false,
                };
            }
            if !self.found {
                intravisit::walk_pat(self, p)
            }
        }
        fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
            if self.found {
                return;
            }
            self.found = match (self.reason, e.kind) {
                (Reason::FieldUse(why), _) => self.field(why, e),
                (Reason::SelectionLimit(n), E::Field(mut base, field)) if self.at(e) => {
                    // The indicated link is the first excess.
                    // Recover the widths of all earlier components
                    // from their own tokens, without comments or parens.
                    let size = |span| (self.locate)(span).map(|s| s.end - s.start);
                    let mut prefix = 0;
                    while let E::Field(inner, name) = base.kind {
                        let Some(width) = size(name.span) else { return };
                        prefix += 1 + width;
                        base = inner;
                    }
                    if let E::Unary(hir::UnOp::Deref, ptr) = base.kind {
                        base = ptr;
                    }
                    let E::Path(hir::QPath::Resolved(None, path)) = base.kind else {
                        return;
                    };
                    let owner = path.segments.last().and_then(|s| size(s.ident.span));
                    matches!((owner,size(field.span)),(Some(a),Some(b))
                        if (prefix == 0 || a + prefix <= history::Selection::MAX_BYTES)
                            && a + prefix + b + 1 == n)
                }
                _ => false,
            };
            if !self.found {
                intravisit::walk_expr(self, e);
            }
        }
    }
    let mut finder = Find {
        tcx,
        types: tcx.typeck(r.def),
        locate,
        site: e.site.context("no construct site")?,
        reason: e.reason,
        found: false,
    };
    finder.visit_body(tcx.hir_body_owned_by(r.def));
    if !finder.found
        && matches!(
            finder.reason,
            Reason::MembersLimit(_) | Reason::SelectionLimit(_)
        )
    {
        finder.found = fields::pattern_limit(tcx, r, finder.site, finder.reason, locate)?;
    }
    ensure!(finder.found, "no source witness for {:?}", e.reason);
    Ok(())
}

pub(super) fn notice(r: &Record) -> Result<Notice> {
    let excluded = r.written.as_ref().err().context("outside with no reason")?;
    if let Some(obstacle) = r.obstacle {
        return Ok(obstacle.kind);
    }
    Ok(match excluded.reason {
        Reason::FieldUse(why) => Notice::Field(why),
        Reason::Repeated => Notice::Repeated,
        Reason::Substitution => Notice::Substitution,
        Reason::DropHint => Notice::DropHint,
        Reason::PatternBinding => Notice::PatternBinding,
        Reason::PatternFields => Notice::PatternFields,
        Reason::BlockAssignment => Notice::BlockAssignment,
        Reason::ReassignedReference => Notice::ReassignedReference,
        Reason::MutableBlock => Notice::MutableBlock,
        Reason::ImplItem => Notice::Impl,
        Reason::MutableSupplier => Notice::MutableSupplier,
        Reason::DropCall => Notice::DropCall,
        Reason::VectorElements => Notice::VectorElements,
        _ => Notice::Outside,
    })
}
