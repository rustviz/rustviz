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
        let E::Path(hir::QPath::Resolved(None, path)) = init.kind else {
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
        let owner = &f.bindings[slot];
        let mut base = Place::named(slot, locate(segment.ident.span).context("absent subject")?);
        let mut rhs_site = locate(init.span).context("unlocated subject")?;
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
        let mut pending = vec![(l.pat, types.expr_ty(init), Vec::new(), false)];
        let mut count = 0;
        while let Some((p, mut t, path, mut through)) = pending.pop() {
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
                        let m = components(tcx, t, false)
                            .find(|c| c.name == field.ident.name)
                            .context("undeclared pattern field")?;
                        let mut route = path.clone();
                        route.push(m.index);
                        pending.push((field.pat, m.ty, route, through));
                    }
                }
                P::Tuple(parts, gap) | P::TupleStruct(_, parts, gap) => {
                    let width = components(tcx, t, false).len();
                    for (j, q) in parts.iter().enumerate() {
                        let i = if gap.as_opt_usize().is_some_and(|n| j >= n) {
                            width.checked_sub(parts.len() - j).context("short tuple")?
                        } else {
                            j
                        };
                        let m = components(tcx, t, false)
                            .nth(i)
                            .context("absent tuple field")?;
                        let mut route = path.clone();
                        route.push(i);
                        pending.push((q, m.ty, route, through));
                    }
                }
                P::Wild => {}
                P::Expr(_) if l.entry.is_some() => {}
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
