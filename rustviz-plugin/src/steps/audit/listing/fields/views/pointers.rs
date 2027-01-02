//! The pointer before its extra shared address. The page must
//! distinguish borrowing its slot from reading through that slot.
use super::*;
pub(super) fn check<'tcx>(
    types: &ty::TypeckResults<'tcx>,
    expr: &hir::Expr<'tcx>,
    operand: &history::Input,
    pointer: ty::Ty<'tcx>,
    h: &history::History,
    locate: &impl Fn(Span) -> Option<Site>,
) -> Result<View> {
    let steps = types.expr_adjustments(expr);
    let (original, again) = if types.expr_ty(expr) == pointer {
        let (outer, inner) = steps.split_last().context("missing address")?;
        ensure!(
            matches!(
                outer.kind,
                Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not))
            ),
            "missing shared address"
        );
        if !inner.is_empty() {
            let ty::Ref(_, target, m) = *pointer.kind() else {
                bail!("wrong pointer type")
            };
            let mode = if m.is_mut() {
                AutoBorrowMutability::Mut {
                    allow_two_phase_borrow: AllowTwoPhase::No,
                }
            } else {
                AutoBorrowMutability::Not
            };
            ensure!(
                inner.len() == 2
                    && matches!(inner[0].kind, Adjust::Deref(DerefAdjustKind::Builtin))
                    && inner[0].target == target
                    && inner[1].target == pointer
                    && matches!(inner[1].kind,Adjust::Borrow(AutoBorrow::Ref(k)) if k==mode),
                "wrong saved address"
            );
        }
        (expr, !inner.is_empty())
    } else {
        let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, x) = expr.kind else {
            bail!("missing pointer address")
        };
        ensure!(
            types.expr_ty(x) == pointer
                && types.expr_adjustments(x).is_empty()
                && (steps.is_empty()
                    || steps.len() == 2
                        && matches!(steps[0].kind, Adjust::Deref(DerefAdjustKind::Builtin))
                        && steps[0].target == pointer
                        && matches!(
                            steps[1].kind,
                            Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not))
                        )),
            "wrong address adjustment"
        );
        (x, false)
    };
    let extent = locate(original.span).context("unlocated pointer")?;
    let view = if let E::Lit(l) = original.kind {
        let rustc_ast::LitKind::Str(text, _) = l.node else {
            bail!("missing string constant")
        };
        ensure!(
            *operand == history::Input::Constant,
            "constant with an operand"
        );
        View::PromotedText {
            site: extent,
            text: text.to_string(),
            reborrow: again,
        }
    } else if *operand == history::Input::Constant {
        ensure!(
            matches!(
                original.kind,
                E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, _)
            ),
            "constant without a shared address"
        );
        View::PromotedAddress {
            site: extent,
            reborrow: again,
        }
    } else {
        let history::Input::From(k) = *operand else {
            bail!("missing pointer input")
        };
        let action = &h.events.get(k).context("pointer address")?.action;
        match original.kind {
            E::Path(ref path)
                if matches!(
                    types.qpath_res(path, original.hir_id),
                    hir::def::Res::Local(_)
                ) =>
            {
                let (source, slot) = match action {
                    Action::Borrow { source, access, .. } if access.direct_shared() => {
                        (*source, true)
                    }
                    Action::Borrow { source, access, .. }
                        if access.through && access.kind == history::BorrowKind::Mutable =>
                    {
                        (*source, false)
                    }
                    Action::Read {
                        source,
                        mode: history::Mode::Share,
                        ..
                    } => (*source, false),
                    _ => bail!("missing pointer transfer"),
                };
                ensure!(
                    slot != again
                        && extent.start <= source.token.start
                        && source.token.end <= extent.end,
                    "wrong pointer at this input"
                );
                if again {
                    View::SavedPointer
                } else {
                    View::Pointer
                }
            }
            E::AddrOf(hir::BorrowKind::Ref, m, _) => {
                let (Action::Borrow { access, .. } | Action::Lend { access, .. }) = action else {
                    bail!("missing inner address")
                };
                ensure!(
                    access.kind
                        == if m.is_mut() {
                            history::BorrowKind::Mutable
                        } else {
                            history::BorrowKind::Shared
                        },
                    "wrong fresh address"
                );
                View::SavedPointer
            }
            E::Call(..) | E::MethodCall(..) => {
                ensure!(
                    matches!(action, Action::Call { path, result, .. }
                    if extent.start <= path.start && path.end <= extent.end && result.is_reference()),
                    "wrong call supplying a pointer"
                );
                View::SavedPointer
            }
            E::Block(_, None) => View::SavedPointer,
            _ => bail!("unidentified pointer"),
        }
    };
    Ok(view)
}
