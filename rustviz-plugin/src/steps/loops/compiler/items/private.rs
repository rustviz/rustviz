//! Close the set of instructions using the private places. Storage
//! boundaries have their own check on each selected walk.
use super::*;
use mir::visit::{PlaceContext, Visitor};

pub(super) fn build<'t>(
    tcx: TyCtxt<'t>,
    file: &File,
    b: &Body<'t>,
    head: Site,
    range: Local,
    into: Location,
    inclusive: bool,
) -> Result<Location> {
    let mut written = None;
    let mut temporaries = vec![];
    let right = |span: Span| {
        span.is_desugaring(DesugaringKind::RangeExpr) && file.original_site(span) == Some(head)
    };
    for (bb, row) in b.basic_blocks.iter_enumerated() {
        for (i, s) in row.statements.iter().enumerate() {
            let S::Assign(a) = &s.kind else { continue };
            if a.0.local != range {
                continue;
            }
            let Rvalue::Aggregate(k, args) = &a.1 else {
                bail!("non-aggregate range")
            };
            temporaries.extend(args.iter().filter_map(moved));
            let mir::AggregateKind::Adt(id, variant, params, annotation, None) = **k else {
                bail!("range aggregate")
            };
            ensure!(
                !inclusive
                    && right(s.source_info.span)
                    && tcx.is_lang_item(id, L::Range)
                    && variant.index() == 0
                    && params.len() == 1
                    && params.type_at(0) == tcx.types.i32
                    && annotation.is_none_or(|i| b
                        .user_type_annotations
                        .get(i)
                        .is_some_and(|ann| ann.inferred_ty == b.local_decls[range].ty
                            && ann.span == s.source_info.span))
                    && args.len() == 2
                    && args.iter().all(|arg| scalar(tcx, b, arg))
                    && a.0.as_local() == Some(range)
                    && bb == into.block
                    && written.replace(at(bb, i)).is_none(),
                "range operands"
            );
        }
        let t = row.terminator();
        if let T::Call {
            args,
            destination,
            target,
            ..
        } = &t.kind
        {
            if destination.local != range {
                continue;
            }
            ensure!(
                inclusive
                    && right(t.source_info.span)
                    && callee(tcx, &t.kind, L::RangeInclusiveNew)
                    && args.len() == 2
                    && args.iter().all(|arg| scalar(tcx, b, &arg.node))
                    && destination.as_local() == Some(range)
                    && *target == Some(into.block)
                    && written.replace(b.terminator_loc(bb)).is_none(),
                "inclusive operands"
            );
            temporaries.extend(args.iter().filter_map(|a| moved(&a.node)));
        }
    }
    let build = written.context("no range")?;
    let start = if inclusive {
        0
    } else {
        build.statement_index + 1
    };
    let closes = &b[into.block].statements[start..];
    ensure!(
        closes.len() == temporaries.len()
            && closes
                .iter()
                .zip(temporaries.into_iter().rev())
                .all(|(s, l)| matches!(s.kind, S::StorageDead(t) if t==l)),
        "range operands were not closed after use"
    );
    Ok(build)
}

struct Uses<'a> {
    protocol: &'a Protocol,
    escaped: Option<(Local, Location)>,
}

impl<'t> Visitor<'t> for Uses<'_> {
    fn visit_local(&mut self, l: Local, _: PlaceContext, at: Location) {
        if self.protocol.private.contains(&l) && !self.protocol.controls.contains(&at) {
            self.escaped = Some((l, at));
        }
    }
}

pub(super) fn check(
    file: &File,
    b: &Body<'_>,
    p: &mut Protocol,
    s: &Syntax,
    context: SyntaxContext,
    dest: Local,
) -> Result<()> {
    let setup = s.items.context("item syntax")?.head;
    let mut names = 0;
    for info in &b.var_debug_info {
        if let mir::VarDebugInfoContents::Place(place) = info.value {
            if !p.private.contains(&place.local) {
                continue;
            }
            ensure!(
                place.as_local() == Some(p.iterator)
                    && info.composite.is_none()
                    && info.source_info.span.ctxt() == context
                    && file.original_site(info.source_info.span) == Some(setup),
                "iterator debug place"
            );
            names += 1;
        }
    }
    ensure!(names == 1, "iterator debug inventory");
    let generated = |span: Span| span.ctxt() == context && span.from_expansion();
    let mut completion = None;
    for (bb, row) in b.basic_blocks.iter_enumerated() {
        for (i, stmt) in row.statements.iter().enumerate() {
            let loc = at(bb, i);
            if p.controls.contains(&loc) {
                continue;
            }
            let span = stmt.source_info.span;
            let hidden = match &stmt.kind {
                S::StorageDead(l) if *l == p.binding => {
                    ensure!(
                        generated(span)
                            && file
                                .original_site(span)
                                .is_some_and(|at| at.end == s.body.end && at.start + 1 == at.end),
                        "wrong item close"
                    );
                    true
                }
                S::StorageLive(l) | S::StorageDead(l) => {
                    p.private.contains(l)
                        || (*l == dest && *l != mir::RETURN_PLACE && generated(span))
                }
                S::Assign(a) if unit(b, a.0, &a.1) => {
                    if p.private.contains(&a.0.local) {
                        ensure!(
                            a.0.local == live(b, p.next.block, 0)?,
                            "wrong unit assignment"
                        );
                        true
                    } else if generated(span) {
                        ensure!(
                            a.0.local != dest
                                && a.0.local != mir::RETURN_PLACE
                                && file.original_site(span) == Some(s.expression)
                                && matches!(row.terminator().kind, T::Goto { .. })
                                && completion.replace(loc).is_none(),
                            "iteration completion"
                        );
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            };
            if hidden {
                ensure!(!row.is_cleanup, "private cleanup");
                p.controls.insert(loc);
            } else {
                ensure!(!generated(span), "extra generated operation at {loc:?}");
            }
        }
        if generated(row.terminator().source_info.span)
            && !p.controls.contains(&b.terminator_loc(bb))
        {
            ensure!(
                matches!(
                    row.terminator().kind,
                    T::Goto { .. } | T::FalseUnwind { .. }
                ),
                "extra generated edge"
            );
            p.controls.insert(b.terminator_loc(bb));
        }
    }
    let mut uses = Uses {
        protocol: p,
        escaped: None,
    };
    for (bb, row) in b.basic_blocks.iter_enumerated() {
        uses.visit_basic_block_data(bb, row);
    }
    ensure!(
        uses.escaped.is_none(),
        "private operand outside iterator at {:?}",
        uses.escaped
    );
    Ok(())
}
