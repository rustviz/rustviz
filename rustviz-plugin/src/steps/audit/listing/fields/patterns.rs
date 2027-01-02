//! Recover the debt of a pattern from its typed occurrences. Find each
//! destination by its identifier, then follow the incoming receipt one
//! instruction back. An implicit projection has no dotted source text.
use super::*;
use crate::steps::written::Place;
use hir::PatKind as P;
use history::{Access, BorrowKind, Event};

pub(super) struct Subject<'tcx> {
    pub pat: &'tcx hir::Pat<'tcx>,
    pub init: Option<&'tcx hir::Expr<'tcx>>,
    pub entry: Option<(&'tcx hir::Expr<'tcx>, bool)>,
}
impl<'tcx> Subject<'tcx> {
    pub(super) fn base(&self) -> Option<&'tcx hir::Expr<'tcx>> {
        let init = self.init?;
        Some(match init.kind {
            E::Unary(hir::UnOp::Deref, p) if self.entry.is_some() => p,
            _ => init,
        })
    }
}

pub(super) fn verify<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    record: &Record,
    events: &[Event],
    observed: &Selections<'tcx>,
    outside: &[Site],
    locate: &impl Fn(Span) -> Option<Site>,
) -> Result<BTreeSet<usize>> {
    let f = record
        .written
        .as_ref()
        .ok()
        .context("pattern without function")?;
    let types = tcx.typeck(record.def);
    let mut paid = BTreeSet::new();
    let mut mentions = events
        .iter()
        .filter_map(|e| match e.action {
            Action::Mention {
                source, pattern, ..
            } if pattern.end <= source.token.start => Some((source, pattern)),
            _ => None,
        })
        .collect::<Vec<_>>();
    if observed.patterns.is_empty() {
        ensure!(mentions.is_empty(), "extra wildcard");
        return Ok(paid);
    }
    let mut installs = BTreeMap::new();
    for (i, e) in events.iter().enumerate() {
        if let Action::Write {
            target,
            rhs,
            input: Input::From(k),
        } = e.action
        {
            if f.bindings
                .get(target.slot)
                .is_some_and(|b| b.token == target.token)
            {
                ensure!(
                    installs
                        .insert(target.token.start, (target, rhs, i, k))
                        .is_none(),
                    "repeated declaration"
                );
            }
        }
    }
    for l in &observed.patterns {
        let at = locate(l.pat.span).context("missing pattern")?;
        if outside
            .iter()
            .any(|s| s.start <= at.start && at.end <= s.end)
        {
            continue;
        }
        let init = l.init.context("uninitialized pattern")?;
        let ptr = l.base().context("missing subject")?;
        let indirect = ptr.hir_id != init.hir_id;
        if indirect {
            ensure!(
                matches!(*types.expr_ty(ptr).kind(),ty::Ref(_,t,_) if t==types.expr_ty(init))
                    && types.type_dependent_def_id(init.hir_id).is_none()
                    && types.expr_adjustments(ptr).is_empty()
                    && types.expr_adjustments(init).is_empty(),
                "wrong pointer for pattern"
            );
        }
        let mut rhs_site = locate(init.span).context("unlocated subject")?;
        let mut base = if l.entry.is_some()
            && !indirect
            && f.bindings.iter().any(|b| b.subject == Some(rhs_site))
        {
            let (slot, b) = f
                .bindings
                .iter()
                .enumerate()
                .find(|(_, b)| b.subject == Some(rhs_site))
                .context("unresolved temporary")?;
            Place::named(slot, b.token)
        } else {
            let E::Path(hir::QPath::Resolved(None, path)) = ptr.kind else {
                bail!("missing subject")
            };
            let [segment] = path.segments else {
                bail!("qualified subject")
            };
            let hir::def::Res::Local(root) = path.res else {
                bail!("unnamed subject")
            };
            let hir::Node::Pat(hir::Pat {
                kind: P::Binding(_, _, name, _),
                ..
            }) = tcx.hir_node(root)
            else {
                bail!("missing subject declaration")
            };
            let slot = f
                .bindings
                .iter()
                .position(|b| locate(name.span) == Some(b.token))
                .context("unresolved subject")?;

            Place::named(slot, locate(segment.ident.span).context("absent subject")?)
        };
        let slot = base.slot;
        let owner = &f.bindings[slot];
        let mut scope = None;
        if let Some((arm, conditional)) = l.entry {
            let body = locate(arm.span.source_callsite()).context("arm expression")?;
            scope = Some(
                file.range(at.start, body.end)
                    .context("missing pattern scope")?,
            );
            rhs_site = if conditional {
                let brace = file
                    .range(body.start, body.start + 1)
                    .context("if-let body")?;
                ensure!(fragment(file, brace) == Some("{"), "opening brace");
                brace
            } else {
                use rustc_lexer::{tokenize, FrontmatterAllowed};
                let pat = fragment(file, at).context("pattern")?;
                let mut pos = at.start;
                let last = tokenize(pat, FrontmatterAllowed::No)
                    .map(|t| {
                        let start = pos;
                        pos += t.len as usize;
                        start
                    })
                    .last()
                    .context("empty pattern")?;
                file.range(last.max(file.lines[at.last - 1]), at.end)
                    .context("pattern completion")?
            };
            base.arrival = Some(rhs_site);
        }
        let mut pending = vec![(l.pat, types.expr_ty(init), Vec::new(), indirect)];
        let mut count = 0;
        while let Some((p, mut t, mut path, mut through)) = pending.pop() {
            let deref = matches!(p.kind, P::Ref(..))
                || types
                    .pat_adjustments()
                    .get(p.hir_id)
                    .is_some_and(|v| !v.is_empty());
            if deref {
                let ty::Ref(_, u, _) = *t.kind() else {
                    bail!("pattern dereference")
                };
                ensure!(!through && path.is_empty(), "nested pattern reference");
                through = true;
                t = u;
            }
            let case = match p.kind {
                P::Struct(ref q, ..) | P::TupleStruct(ref q, ..)
                    if t.ty_adt_def().is_some_and(|d| d.is_enum()) =>
                {
                    let d = t.ty_adt_def().unwrap();
                    ensure!(
                        path.is_empty() && (d.variants().len() == 1 || l.entry.is_some()),
                        "unproved downcast"
                    );
                    let def = types
                        .qpath_res(q, p.hir_id)
                        .opt_def_id()
                        .context("undetermined constructor")?;
                    let i = d
                        .variants()
                        .iter()
                        .position(|v| v.def_id == def || v.ctor_def_id() == Some(def))
                        .context("wrong alternative")?;
                    path.push(i);
                    Some(i)
                }
                _ => None,
            };
            match p.kind {
                P::Binding(_, _, ident, inner) => {
                    count += 1;
                    let name = locate(ident.span).context("hidden pattern name")?;
                    let (target, rhs, i, k) = installs
                        .remove(&name.start)
                        .context("unfilled pattern name")?;
                    ensure!(
                        target.token == name && rhs == rhs_site && k + 1 == i && paid.insert(k),
                        "different pattern receipt"
                    );
                    let e = &events[k];
                    let mode = types
                        .pat_binding_modes()
                        .get(p.hir_id)
                        .context("absent binding mode")?;
                    let dest = &f.bindings[target.slot];
                    let value = crate::steps::lowered::classify(tcx, file, t, p.span)
                        .ok()
                        .context("unknown pattern input")?;
                    ensure!(
                        dest.mutable == mode.1.is_mut()
                            && scope.is_none_or(|s| s == dest.scope && dest.declared == rhs_site)
                            && e.row == base.date().first
                            && events[i].row == e.row,
                        "pattern mutability or date"
                    );
                    let (source, field) = match (&e.action, mode.0) {
                        (
                            Action::Read {
                                source,
                                field,
                                mode,
                                ..
                            },
                            hir::ByRef::No,
                        ) if !through
                            && dest.ty == value
                            && *mode
                                == if value.moves() {
                                    Mode::Move
                                } else {
                                    Mode::Copy
                                } =>
                        {
                            (source, field)
                        }
                        (
                            Action::Load {
                                source,
                                field,
                                result,
                                implicit: false,
                                base_end,
                                ..
                            },
                            hir::ByRef::No,
                        ) if through
                            && *result == value
                            && dest.ty == value
                            && !value.moves()
                            && *base_end == base.date().end =>
                        {
                            (source, field)
                        }
                        (
                            Action::Read {
                                source,
                                field,
                                mode: Mode::Share,
                                ..
                            },
                            hir::ByRef::Yes(_, hir::Mutability::Not),
                        ) if through && matches!(owner.ty, Kind::Shared(_)) => (source, field),
                        (
                            Action::Borrow {
                                source,
                                field,
                                access,
                                ..
                            },
                            hir::ByRef::Yes(hir::Pinnedness::Not, m),
                        ) => {
                            let kind = if m.is_mut() {
                                BorrowKind::Mutable
                            } else {
                                BorrowKind::Shared
                            };
                            ensure!(
                                *access == Access { kind, through }
                                    && (!through || owner.ty.is_mutable_reference()),
                                "wrong pattern access"
                            );
                            (source, field)
                        }
                        _ => bail!("different pattern action"),
                    };
                    ensure!(*source == base.supplying(name), "different pattern source");
                    match field {
                        None => ensure!(path.is_empty(), "lost pattern path"),
                        Some(field) => {
                            let m = owner
                                .members
                                .get(field.index)
                                .context("unknown selected child")?;
                            ensure!(
                                field.prefix.is_empty()
                                    && field.token == name
                                    && field.path == path
                                    && m.path == path
                                    && m.visible
                                    && m.definition == field.definition
                                    && m.name == field.spelling
                                    && field.ty == value
                                    && base.token.end - base.token.start + 1 + m.name.len()
                                        <= history::Selection::MAX_BYTES,
                                "different pattern selection"
                            );
                        }
                    }
                    if let Some(q) = inner {
                        pending.push((q, t, path, through))
                    }
                }
                P::Ref(q, ..) => pending.push((q, t, path, through)),
                P::Struct(_, fields, _) => {
                    for field in fields {
                        let m = layer(tcx, t, false, case)
                            .find(|c| c.name == field.ident.name)
                            .context("undeclared pattern field")?;
                        let mut route = path.clone();
                        route.push(m.index);
                        pending.push((field.pat, m.ty, route, through));
                    }
                }
                P::Tuple(parts, gap) | P::TupleStruct(_, parts, gap) => {
                    let width = layer(tcx, t, false, case).len();
                    for (j, q) in parts.iter().enumerate() {
                        let i = if gap.as_opt_usize().is_some_and(|n| j >= n) {
                            width.checked_sub(parts.len() - j).context("short tuple")?
                        } else {
                            j
                        };
                        let m = layer(tcx, t, false, case)
                            .nth(i)
                            .context("absent tuple field")?;
                        let mut route = path.clone();
                        route.push(i);
                        pending.push((q, m.ty, route, through));
                    }
                }
                P::Wild => {}
                P::Or(_)
                    if l.entry.is_some()
                        && path.is_empty()
                        && p.walk_short(|child| !matches!(child.kind, P::Binding(..))) => {}
                P::Expr(_) | P::Range(..) if l.entry.is_some() && path.is_empty() => {}
                _ => bail!("unexpected pattern"),
            }
        }
        if count == 0 {
            let n = mentions
                .iter()
                .position(|&(s, p)| s == base && p == at)
                .context("missing name-free pattern")?;
            mentions.swap_remove(n);
        }
    }
    ensure!(mentions.is_empty(), "extra mention");
    Ok(paid)
}

// A limit on an implicit selection has the receiver as its site.
// Independently follow just the route to that binding. Charge the
// whole family at the opening constructor instead of an identifier.
pub(in crate::steps::audit::listing) fn pattern_limit(
    tcx: TyCtxt<'_>,
    record: &Record,
    site: Site,
    reason: Reason,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<bool> {
    let mut selections = Selections::default();
    selections.visit_body(tcx.hir_body_owned_by(record.def));
    let types = tcx.typeck(record.def);
    for entry in selections.patterns {
        let Some(init) = entry.base() else { continue };
        let (width, name) = match init.kind {
            E::Path(hir::QPath::Resolved(None, path)) => {
                let [segment] = path.segments else { continue };
                let Some(base) = locate(segment.ident.span) else {
                    continue;
                };
                (base.end - base.start, segment.ident.name.as_str().len())
            }
            E::AddrOf(hir::BorrowKind::Ref, _, _) if entry.entry.is_some() => (1, 1),
            E::Call(..) | E::MethodCall(..) | E::Struct(..) if entry.entry.is_some() => {
                (1, "temp".len())
            }
            _ => continue,
        };
        let mut todo = vec![(entry.pat, types.expr_ty(init).peel_refs(), width)];
        while let Some((p, t, mut bytes)) = todo.pop() {
            let Some(at) = locate(p.span) else { continue };
            if at.start > site.start || site.end > at.end {
                continue;
            }
            let mut case = None;
            if let P::Struct(ref q, ..) | P::TupleStruct(ref q, ..) = p.kind {
                if let Some(d) = t.ty_adt_def().filter(|d| d.is_enum()) {
                    let id = types
                        .qpath_res(q, p.hir_id)
                        .opt_def_id()
                        .context("missing variant")?;
                    let (i, v) = d
                        .variants()
                        .iter()
                        .enumerate()
                        .find(|(_, v)| v.def_id == id || v.ctor_def_id() == Some(id))
                        .context("missing case")?;
                    if let Reason::MembersLimit(n) = reason {
                        if at == site {
                            let mut has_name = false;
                            p.each_binding(|_, _, _, _| has_name = true);
                            return Ok(has_name && charged_tree(tcx, t, name, true) == Some(n));
                        }
                    }
                    case = Some(i);
                    bytes +=
                        1 + crate::steps::lowered::types::spelling(tcx, v.def_id, v.name).len();
                }
            }
            let fields = || layer(tcx, t, false, case);
            let child = |m: Component<'_>| {
                let component = m.spelling(tcx);
                let extra = if case.is_some() && !(fields().len() == 1 && component == "0") {
                    2
                } else {
                    0
                };
                bytes + 1 + component.len() + extra
            };
            match p.kind {
                P::Binding(_, _, _, inner) => {
                    if at == site
                        && matches!(reason,Reason::SelectionLimit(n) if n==bytes && n>history::Selection::MAX_BYTES)
                    {
                        return Ok(true);
                    }
                    if let Some(q) = inner {
                        todo.push((q, t, bytes))
                    }
                }
                P::Struct(_, names, _) => {
                    for f in names {
                        let m = fields()
                            .find(|c| c.name == f.ident.name)
                            .context("unknown field")?;
                        todo.push((f.pat, m.ty, child(m)));
                    }
                }
                P::Tuple(parts, gap) | P::TupleStruct(_, parts, gap) => {
                    for (j, q) in parts.iter().enumerate() {
                        let i = if gap.as_opt_usize().is_some_and(|before| before <= j) {
                            fields()
                                .len()
                                .checked_sub(parts.len() - j)
                                .context("short product")?
                        } else {
                            j
                        };
                        let m = fields().nth(i).context("unknown tuple position")?;
                        todo.push((q, m.ty, child(m)));
                    }
                }
                P::Ref(q, ..) => todo.push((q, t, bytes)),
                _ => (),
            }
        }
    }
    Ok(false)
}
