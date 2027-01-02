//! Recover a conversion at its argument by walking forward from
//! the unadjusted HIR type. No order or position comes from the
//! instructions which deliver the pointer.
mod pointers;
mod temporaries;
use super::*;
use history::View;
use rustc_middle::ty::adjustment::{
    Adjust, AllowTwoPhase, AutoBorrow, AutoBorrowMutability, DerefAdjustKind,
};
use rustc_span::sym;

pub(super) fn check<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    types: &ty::TypeckResults<'tcx>,
    e: &hir::Expr<'tcx>,
    call: &Action,
    proof: &crate::steps::replay::Proof,
    locate: &impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let h = &proof.observed;
    let Action::Call {
        args,
        views,
        format,
        ..
    } = call
    else {
        bail!("missing call")
    };
    if format.is_some() {
        ensure!(views.is_empty(), "unexpected format conversion");
        return Ok(());
    }
    let inputs: Vec<_> = match e.kind {
        E::MethodCall(_, receiver, rest, _) => std::iter::once(receiver).chain(rest).collect(),
        E::Call(_, rest) => rest.iter().collect(),
        E::Binary(_, x, y) | E::AssignOp(_, x, y) => vec![x, y],
        _ => bail!("unrecognized borrow consumer"),
    };
    ensure!(args.len() == inputs.len(), "missing call operand");
    let mut actual = BTreeMap::new();
    for (i, expr) in inputs.into_iter().enumerate() {
        temporaries::check(tcx, file, types, expr, &args[i], h, locate)?;
        let steps = types.expr_adjustments(expr);
        if let ty::Ref(_, pointer, mir_mutability) = *types.expr_ty_adjusted(expr).kind() {
            if pointer.is_ref() && !mir_mutability.is_mut() {
                let view = pointers::check(types, expr, &args[i], pointer, h, locate)?;
                if let View::PromotedAddress { site, .. } = view {
                    ensure!(
                        proof.addresses.iter().any(|(p, _)| *p == site),
                        "missing promoted address"
                    );
                }
                actual.insert(i, view);
                continue;
            }
        }
        if !steps
            .iter()
            .any(|s| matches!(s.kind, Adjust::Deref(DerefAdjustKind::Overloaded(_))))
        {
            continue;
        }
        let mut steps = steps.iter();
        let mut owner = types.expr_ty(expr);
        if let ty::Ref(_, t, _) = *owner.kind() {
            ensure!(
                steps.next().is_some_and(|s| matches!(
                    s.kind,
                    Adjust::Deref(DerefAdjustKind::Builtin)
                ) && s.target == t),
                "missing address dereference"
            );
            owner = t;
        }
        let ty::Adt(d, p) = *owner.kind() else {
            bail!("view of a non-owner")
        };
        let deref = steps.next().context("missing view")?;
        let Adjust::Deref(DerefAdjustKind::Overloaded(op)) = deref.kind else {
            bail!("wrong dereference")
        };
        let mutable = op.mutbl.is_mut();
        let item = match *deref.target.kind() {
            ty::Str if !mutable && tcx.lang_items().string() == Some(d.did()) => View::Text,
            ty::Slice(element)
                if tcx.is_diagnostic_item(sym::Vec, d.did()) && p.type_at(0) == element =>
            {
                if mutable {
                    View::MutableSlice
                } else {
                    View::Slice
                }
            }
            _ => bail!("different view type"),
        };
        let borrow = steps.next().context("missing view reborrow")?;
        let expected = if mutable {
            AutoBorrowMutability::Mut {
                allow_two_phase_borrow: AllowTwoPhase::Yes,
            }
        } else {
            AutoBorrowMutability::Not
        };
        ensure!(
            steps.next().is_none()
                && matches!(borrow.kind,Adjust::Borrow(AutoBorrow::Ref(k)) if k==expected)
                && matches!(*borrow.target.kind(),ty::Ref(_,t,m) if t==deref.target && m.is_mut()==mutable),
            "wrong view reborrow"
        );
        if item == View::Text {
            ensure!(
                matches!(args[i],history::Input::From(k) if h.shared.slices.contains(&k)),
                "missing string conversion"
            );
        } else {
            actual.insert(i, item);
        }
    }
    ensure!(&actual == views, "wrong call conversion");
    Ok(())
}
