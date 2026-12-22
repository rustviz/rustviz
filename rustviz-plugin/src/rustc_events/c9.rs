//! Independent eligibility test for the C9 inventory exception.
//! Re-read the complete instruction, including projection indices.
//! No product contracts, serialized operands, or inventory categories.
use rustc_middle::{
    mir::{
        visit::{PlaceContext, Visitor},
        *,
    },
    ty::{self, Ty, TyCtxt, TypeVisitableExt},
};

struct Ends<'a, 'tcx>(&'a Body<'tcx>, bool);
impl<'tcx> Visitor<'tcx> for Ends<'_, 'tcx> {
    fn visit_local(&mut self, l: Local, _: PlaceContext, _: Location) {
        let body = self.0;
        let d = &body.local_decls[l];
        self.1 &= !body.args_iter().any(|arg| l == arg)
            && !d.is_user_variable()
            && !d.is_ref_for_guard()
            && !matches!(d.local_info(), LocalInfo::StaticRef { .. })
            && !body
                .var_debug_info
                .iter()
                .any(|v| matches!(v.value, VarDebugInfoContents::Place(p) if p.local == l));
    }
    fn visit_place(&mut self, p: &Place<'tcx>, ctx: PlaceContext, at: Location) {
        self.1 &= !p.is_indirect();
        self.super_place(p, ctx, at);
    }
}

fn inert<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, value: Ty<'tcx>) -> bool {
    let root = tcx.erase_and_anonymize_regions(value);
    if root.needs_drop(tcx, body.typing_env(tcx)) {
        return false;
    }
    let mut work = vec![root];
    let mut seen = std::collections::HashSet::new();
    while let Some(ty) = work.pop() {
        if !seen.insert(ty) {
            continue;
        }
        if seen.len() > 512 || ty.has_param() || ty.has_infer() || ty.has_aliases() {
            return false;
        }
        match *ty.kind() {
            ty::Adt(adt, substs) => {
                if substs.regions().next().is_some() {
                    return false;
                }
                work.extend(substs.types());
                for variant in adt.variants().iter() {
                    work.extend(variant.fields.iter().map(|f| crate::facts::type_parts::field_ty(tcx, body, f, substs)));
                }
            }
            ty::Closure(_, args) => work.extend(args.as_closure().upvar_tys().iter()),
            ty::Array(element, _) => work.push(element),
            ty::Tuple(parts) => work.extend(parts.iter()),
            _ if ty.is_primitive() && !ty.is_any_ptr() || ty.is_never() => (),
            _ => return false,
        }
    }
    true
}

pub(super) fn check<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    at: Location,
    place: Place<'tcx>,
) -> bool {
    let mut ends = Ends(body, true);
    let bb = &body[at.block];
    if let Some(stmt) = bb.statements.get(at.statement_index) {
        if !matches!(stmt.kind, StatementKind::Assign(..)) {
            return false;
        }
        ends.visit_statement(stmt, at);
    } else {
        if !matches!(bb.terminator().kind, TerminatorKind::Call { .. }) {
            return false;
        }
        ends.visit_terminator(bb.terminator(), at);
    }
    if !ends.1
        || matches!(
            tcx.def_kind(body.source.def_id()),
            rustc_hir::def::DefKind::Static { .. }
        )
    {
        return false;
    }
    inert(tcx, body, place.ty(body, tcx).ty)
}
