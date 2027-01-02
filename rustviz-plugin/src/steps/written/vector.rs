//! Read the standard macro's three resolved call trees. Re-enter
//! ordinary expression checking only at a written input.
use super::*;
use crate::steps::{expansion::Tokens, history::Constructor, vectors};
use rustc_span::{sym, Symbol};

impl<'tcx> Reader<'_, 'tcx> {
    fn library_call(
        &self,
        inv: vectors::Invocation,
        e: &hir::Expr<'tcx>,
    ) -> Check<(DefId, &'tcx hir::Expr<'tcx>, &'tcx [hir::Expr<'tcx>])> {
        let (id, f, args) = self.generated_call(e)?;
        if id.is_local()
            || self.cx.crate_name(id.krate).as_str() != "alloc"
            || [e, f].iter().any(|x| x.span.ctxt().outer_expn() != inv.id)
            || !self.types.expr_adjustments(f).is_empty()
            || !matches!(*self.types.expr_ty(f).kind(), ty::FnDef(def, _) if id == def)
        {
            return Err((Call, inv.span));
        }
        Ok((id, f, args))
    }

    fn list_inputs(
        &self,
        inv: vectors::Invocation,
        write: &hir::Expr<'tcx>,
        element: Ty<'tcx>,
    ) -> Check<&'tcx [hir::Expr<'tcx>]> {
        let bad = (Call, inv.span);
        let (intrinsic, _, [allocation, array]) = self.library_call(inv, write)? else {
            return Err(bad);
        };
        let (make, callee, []) = self.library_call(inv, allocation)? else {
            return Err(bad);
        };
        let E::Array(items) = array.kind else {
            return Err(bad);
        };
        let array_ty = self.types.expr_ty(array);
        let ty::Array(t, n) = *array_ty.kind() else {
            return Err(bad);
        };
        let ty::FnDef(_, args) = *self.types.expr_ty(callee).kind() else {
            return Err(bad);
        };
        if self.cx.item_name(intrinsic).as_str() != "write_box_via_move"
            || self.cx.item_name(self.cx.parent(intrinsic)).as_str() != "intrinsics"
            || self.cx.def_kind(make) != DefKind::AssocFn
            || self.cx.item_name(make).as_str() != "new_uninit"
            || !self.types.expr_ty(allocation).is_box()
            || self.types.expr_ty(write) != self.types.expr_ty(allocation)
            || args.len() != 1
            || args[0].as_type() != Some(array_ty)
            || array.span.ctxt().outer_expn() != inv.id
            || [allocation, write, array]
                .iter()
                .any(|x| !self.types.expr_adjustments(x).is_empty())
            || t != element
            || items.is_empty()
            || n.try_to_target_usize(self.cx) != Some(items.len() as u64)
        {
            return Err(bad);
        }
        Ok(items)
    }

    pub(super) fn vector(&mut self, e: &hir::Expr<'tcx>, inv: vectors::Invocation) -> Check<Expr> {
        let tokens = Tokens::read(self.file, inv.span)?;
        if !self.bangs.remove(&tokens.bang) {
            return Err((Expansion, inv.span));
        }
        let (id, f, args) = self.library_call(inv, e)?;
        let owner = self.types.hir_owner.def_id;
        let result = self.types.expr_ty(e);
        let ty = kind(self.cx, self.file, owner, result, inv.span)?;
        let ty::Adt(d, params) = *result.kind() else {
            return Err((Type, inv.span));
        };
        if !self.cx.is_diagnostic_item(sym::Vec, d.did()) {
            return Err((Type, inv.span));
        }
        let item = params.type_at(0);
        let standard = |name| self.cx.is_diagnostic_item(Symbol::intern(name), id);
        let (constructor, fields) = match args {
            [] if vectors::is_new(self.cx, id) && tokens.body.is_empty() => {
                let ty::FnDef(_, call_args) = *self.types.expr_ty(f).kind() else {
                    return Err((Call, inv.span));
                };
                if !matches!(call_args.as_slice(), [t] if t.as_type()==Some(item)) {
                    return Err((Call, inv.span));
                }
                (Constructor::EmptyVector, vec![])
            }
            [write] if standard("box_assume_init_into_vec_unsafe") => {
                let elements = self.list_inputs(inv, write, item)?;
                let fields = elements
                    .iter()
                    .enumerate()
                    .map(|(i, arg)| self.ingredient(i, None, arg, item))
                    .collect::<Check<_>>()?;
                (Constructor::List, fields)
            }
            [value, count] if standard("vec_from_elem") => {
                let element = kind(self.cx, self.file, owner, item, value.span)?;
                let fields = vec![
                    self.ingredient(0, None, value, item)?,
                    self.ingredient(1, None, count, self.cx.types.usize)?,
                ];
                let initialization =
                    vectors::repeat::initialization(self.cx, item).ok_or((Call, inv.span))?;
                (
                    Constructor::Repeat {
                        element,
                        initialization,
                    },
                    fields,
                )
            }
            _ => return Err((Call, inv.span)),
        };
        let site = self.file.written(inv.span)?;
        *self.transfers.entry(site.last).or_default() += 1;
        Ok(Expr {
            site,
            ungrouped: site,
            ty,
            form: Form::Build {
                shape: Shape {
                    head: tokens.path,
                    constructor,
                },
                fields,
            },
        })
    }
}
