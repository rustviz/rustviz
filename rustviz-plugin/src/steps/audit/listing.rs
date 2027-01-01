//! Recover the editable definitions from rustc, before using the
//! proposed inventory. Several rustc byte ranges can have one path
//! and several modules can have one rustc byte range.
mod authors;
mod cost;
mod fields;
mod names;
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
        expression(tcx, file, r, &locate)?;
        fields::inspect(tcx, file, r, locate).with_context(|| format!("inputs for {}", r.name))?;
        if let Ok(f) = &r.written {
            let associated = tcx.def_kind(def) == DefKind::AssocFn;
            if associated {
                ensure!(
                    method_limit(tcx, def)?.is_none() && f.parameters != 0,
                    "not an ordinary inherent method"
                );
            }
            for (position, b) in f.bindings.iter().enumerate() {
                if associated && position == 0 {
                    ensure!(
                        b.name == "self"
                            && b.spelling == b.name
                            && fragment(file, b.token) == Some("self"),
                        "missing receiver token"
                    );
                    continue;
                }
                // Debug names and symbols are NFC. A leading r# is
                // required in the display only for a reserved word.
                let sym = rustc_span::Symbol::intern(&b.name);
                let reserved = rustc_span::Ident::new(sym, tcx.def_span(def)).is_reserved();
                if reserved {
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
pub(super) fn notices(file: &File, records: &[Record]) -> BTreeMap<u32, String> {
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

pub(super) fn notice(r: &Record) -> Result<Notice> {
    let excluded = r.written.as_ref().err().context("outside with no reason")?;
    Ok(match excluded.reason {
        Reason::FieldUse(why) => Notice::Field(why),
        Reason::Repeated => Notice::Repeated,
        Reason::Substitution => Notice::Substitution,
        Reason::DropHint => Notice::DropHint,
        Reason::If => Notice::If,
        Reason::Match => Notice::Match,
        Reason::BlockAssignment => Notice::BlockAssignment,
        Reason::MutableBlock => Notice::MutableBlock,
        Reason::MethodBody(why) => Notice::Method(why),
        Reason::DropCall => Notice::DropCall,
        Reason::VectorElements => Notice::VectorElements,
        _ => Notice::Outside,
    })
}

// Use the associated item's kind and the parent's actual header.
// This check also covers a method whose body has no field access.
fn method_limit(
    tcx: TyCtxt<'_>,
    def: rustc_hir::def_id::LocalDefId,
) -> Result<Option<crate::steps::words::MethodLimit>> {
    use crate::steps::words::MethodLimit::*;
    use rustc_hir as hir;
    let id = def.to_def_id();
    ensure!(
        tcx.def_kind(id) == DefKind::AssocFn,
        "free function in an impl"
    );
    let Some(owner) = tcx.inherent_impl_of_assoc(id) else {
        return Ok(Some(Trait));
    };
    if !tcx.associated_item(id).is_method() {
        return Ok(Some(NoSelf));
    }
    let hir::Node::ImplItem(item) = tcx.hir_node_by_def_id(def) else {
        bail!("missing method");
    };
    let hir::ImplItemKind::Fn(sig, _) = item.kind else {
        bail!("expected a function");
    };
    if sig.decl.implicit_self() == hir::ImplicitSelfKind::None {
        return Ok(Some(TypedSelf));
    }
    let hir::Node::Item(hir::Item {
        kind: ItemKind::Impl(imp),
        ..
    }) = tcx.hir_node_by_def_id(owner.expect_local())
    else {
        bail!("missing implementation");
    };
    if !imp.generics.params.is_empty() || !imp.generics.predicates.is_empty() {
        return Ok(Some(Parameters));
    }
    if let hir::TyKind::Path(hir::QPath::Resolved(None, path)) = imp.self_ty.kind {
        if let hir::def::Res::Def(DefKind::Struct, d) = path.res {
            if let Some(local) = d.as_local() {
                if matches!(
                    tcx.hir_node_by_def_id(local),
                    hir::Node::Item(hir::Item {
                        kind: ItemKind::Struct(_, _, hir::VariantData::Struct { .. }),
                        ..
                    })
                ) {
                    return Ok((tcx.generics_of(d).count() > 0).then_some(Parameters));
                }
            }
        }
    }
    Ok(Some(Record))
}

// A construct-specific notice must have a witness at the exact
// interval where the source reader stopped. Grouping can surround
// the keyword. Neither a comment nor a generated match will do.
fn expression(
    tcx: TyCtxt<'_>,
    file: &File,
    r: &Record,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    use rustc_hir::{
        self as hir,
        intravisit::{self, Visitor},
        ExprKind as E,
    };
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let Err(e) = &r.written else { return Ok(()) };
    if let Reason::MethodBody(why) = e.reason {
        ensure!(
            e.site == Some(r.heading) && method_limit(tcx, r.def)? == Some(why),
            "wrong enclosing item"
        );
        return Ok(());
    }
    if !matches!(
        e.reason,
        Reason::If
            | Reason::Match
            | Reason::BlockAssignment
            | Reason::MutableBlock
            | Reason::DropCall
            | Reason::FieldUse(_)
            | Reason::SelectionLimit(_)
            | Reason::MembersLimit(_)
            | Reason::VectorElements
    ) {
        return Ok(());
    }
    struct Find<'a, 'tcx> {
        tcx: TyCtxt<'tcx>,
        types: &'tcx rustc_middle::ty::TypeckResults<'tcx>,
        file: &'a File,
        locate: &'a dyn Fn(Span) -> Option<Site>,
        site: Site,
        reason: Reason,
        found: bool,
    }
    impl Find<'_, '_> {
        fn keyword(&self, keyword: &str) -> bool {
            let Some(text) = fragment(self.file, self.site) else {
                return false;
            };
            let mut i = 0;
            tokenize(text, FrontmatterAllowed::No).any(|t| {
                let start = i;
                i += t.len as usize;
                t.kind == K::Ident && &text[start..i] == keyword
            })
        }
        fn at(&self, e: &hir::Expr<'_>) -> bool {
            !e.span.from_expansion() && (self.locate)(e.span) == Some(self.site)
        }
        fn field(&self, why: FieldLimit, e: &hir::Expr<'_>) -> bool {
            use FieldLimit::*;
            match (why, e.kind) {
                (Update, E::Struct(_, _, hir::StructTailExpr::Base(_))) => self.at(e),
                (_, E::Field(base, ident)) if self.at(e) => match why {
                    Number => ident.name.as_str().parse::<usize>().is_ok(),
                    Nested => matches!(base.kind, E::Field(..)),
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
                        matches!(base.kind, E::Call(..) | E::MethodCall(..) | E::Struct(..))
                    }
                    Base => {
                        !matches!(base.kind,E::Path(hir::QPath::Resolved(_,p)) if matches!(p.res, hir::def::Res::Local(_)))
                    }
                    _ => false,
                },
                _ => false,
            }
        }
        fn drop_call(&self, f: &hir::Expr<'_>) -> bool {
            use rustc_middle::ty;
            let E::Path(hir::QPath::Resolved(_, path)) = f.kind else {
                return false;
            };
            if !self.at(f) {
                return false;
            }
            let Some(name) = path.segments.last().map(|s| s.ident) else {
                return false;
            };
            let ty::FnDef(id, _) = *self.types.expr_ty(f).kind() else {
                return false;
            };
            !id.is_local()
                && self.tcx.crate_name(id.krate).as_str() == "core"
                && self.tcx.get_diagnostic_item(rustc_span::sym::mem_drop) == Some(id)
                && matches!(
                    (self.locate)(name.span).and_then(|s| fragment(self.file, s)),
                    Some("drop" | "r#drop")
                )
        }

        // On the pin only the list arm of the standard macro calls
        // this function. Its identity distinguishes both an empty
        // invocation and repetition, even with a zero count.
        fn vector_elements(&self, e: &hir::Expr<'_>) -> bool {
            let E::Call(func, [_]) = e.kind else {
                return false;
            };
            let data = e.span.ctxt().outer_expn_data();
            let Some(id) = data.macro_def_id else {
                return false;
            };
            if id.is_local()
                || data.parent != rustc_span::ExpnId::root()
                || data.call_site.from_expansion()
                || (self.locate)(data.call_site) != Some(self.site)
                || self.tcx.crate_name(id.krate).as_str() != "alloc"
                || self
                    .tcx
                    .get_diagnostic_item(rustc_span::Symbol::intern("vec_macro"))
                    != Some(id)
            {
                return false;
            }
            let rustc_middle::ty::FnDef(call, _) = *self.types.expr_ty(func).kind() else {
                return false;
            };
            let list = rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe");
            if call.krate != id.krate || self.tcx.get_diagnostic_item(list) != Some(call) {
                return false;
            }
            let Some(text) = fragment(self.file, self.site) else {
                return false;
            };
            let mut i = 0;
            let mut previous = "";
            let tokens = tokenize(text, FrontmatterAllowed::No).filter_map(|t| {
                let start = i;
                i += t.len as usize;
                match t.kind {
                    K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => None,
                    _ => Some((t.kind, &text[start..i])),
                }
            });
            for (kind, text) in tokens {
                if kind == K::Bang {
                    return matches!(previous, "vec" | "r#vec");
                }
                previous = text;
            }
            false
        }

        fn braces(&self, e: &hir::Expr<'_>) -> bool {
            let E::Block(block, _) = e.kind else {
                return false;
            };
            self.at(e)
                && !block.span.from_expansion()
                && (self.locate)(block.span).is_some_and(|at| {
                    let Some(s) = fragment(self.file, at) else {
                        return false;
                    };
                    at.start >= self.site.start
                        && at.end <= self.site.end
                        && s.starts_with('{')
                        && s.ends_with('}')
                })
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
                        use rustc_middle::ty;
                        let hir::PatKind::Binding(_, _, ident, _) = p.kind else {
                            return;
                        };
                        let ty::Adt(d, _) = *self.types.pat_ty(p).peel_refs().kind() else {
                            return;
                        };
                        d.is_struct()
                            && d.did().is_local()
                            && !d.repr().packed()
                            && d.non_enum_variant().ctor.is_none()
                            && d.all_fields().fold(0usize, |bytes, f| {
                                bytes
                                    .saturating_add(ident.name.as_str().len())
                                    .saturating_add(f.name.as_str().len())
                                    .saturating_add(crate::steps::history::Member::OVERHEAD)
                            }) == measured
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
                (Reason::DropCall, E::Call(f, _)) => self.drop_call(f),
                (Reason::VectorElements, _) => self.vector_elements(e),
                (Reason::FieldUse(why), _) => self.field(why, e),
                (Reason::SelectionLimit(n), E::Field(base, field)) if self.at(e) => {
                    let base = match base.kind {
                        E::Unary(hir::UnOp::Deref, ptr) => ptr,
                        _ => base,
                    };
                    let E::Path(hir::QPath::Resolved(None, path)) = base.kind else {
                        return;
                    };
                    let size = |span| (self.locate)(span).map(|s| s.end - s.start);
                    let owner = path.segments.last().and_then(|s| size(s.ident.span));
                    matches!((owner,size(field.span)),(Some(a),Some(b)) if a+b+1==n)
                }
                (Reason::If, E::If(..)) => self.at(e) && self.keyword("if"),
                (
                    Reason::Match,
                    E::Match(_, _, hir::MatchSource::Normal | hir::MatchSource::Postfix),
                ) => self.at(e) && self.keyword("match"),
                (Reason::BlockAssignment, E::Assign(_, rhs, _) | E::AssignOp(_, _, rhs)) => {
                    self.braces(rhs)
                }
                (Reason::MutableBlock, E::Block(..)) => {
                    self.braces(e)
                        && matches!(self.types.expr_ty(e).kind(),rustc_middle::ty::Ref(_,_,m) if m.is_mut())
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
        file,
        types: tcx.typeck(r.def),
        locate,
        site: e.site.context("no construct site")?,
        reason: e.reason,
        found: false,
    };
    finder.visit_body(tcx.hir_body_owned_by(r.def));
    ensure!(finder.found, "no source witness for {:?}", e.reason);
    Ok(())
}
