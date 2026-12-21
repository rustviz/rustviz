//! Direct address formation and pointer casts into a named slot.
//! A raw address of a local creates no Ref. A conversion of &x does.
use super::*;
use rustc_hir::{
    intravisit::{self, Visitor},
    Expr, ExprKind,
};
use rustc_middle::ty::adjustment::PointerCoercion;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) struct Receipt {
    #[serde(serialize_with = "location")]
    pub store: Location,
    pub destination: PlaceId,
    pub origin: Formation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) enum Formation {
    Address {
        source: Named,
        mutable: bool,
    },
    ThroughReference {
        source: Named,
        mutable: bool,
        #[serde(serialize_with = "location")]
        issue: Location,
        loan: usize,
        #[serde(serialize_with = "location")]
        address: Location,
        raw: PlaceId,
        pointer: String,
        cast: Option<String>,
    },
    Item {
        function: String,
        item: u32,
    },
}

struct Written<'h>(rustc_span::Span, Vec<&'h Expr<'h>>);

impl<'h> Visitor<'h> for Written<'h> {
    fn visit_expr(&mut self, e: &'h Expr<'h>) {
        if e.span.source_equal(self.0)
            && e.span.ctxt() == self.0.ctxt()
            && matches!(e.kind, ExprKind::AddrOf(..) | ExprKind::Path(..))
        {
            self.1.push(e);
        }
        intravisit::walk_expr(self, e);
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(in crate::text_oracle::v2::verify) fn written_pointer(
        &self,
        at: Location,
    ) -> Option<&'tcx Expr<'tcx>> {
        let span = self.mir.source_info(at).span;
        if span.is_dummy() || span.from_expansion() {
            return None;
        }
        let body = self
            .tcx
            .hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?;
        let mut written = Written(span, vec![]);
        written.visit_body(body);
        let [expr] = written.1.as_slice() else {
            return None;
        };
        Some(*expr)
    }

    pub(super) fn reference_pointer(
        &self,
        at: Location,
        raw: Place<'tcx>,
        src: Place<'tcx>,
        mutable: bool,
        cast: Option<String>,
    ) -> Option<Formation> {
        if src.projection.as_slice() != [ProjectionElem::Deref]
            || !self.independent_slot(src.local)
            || self.mir.local_decls[src.local].is_user_variable()
            || self.names.contains_key(&src.local)
        {
            return None;
        }
        let &[issue] = self.definitions.get(&src.local)?.as_slice() else {
            return None;
        };
        if issue.successor_within_block() != at
            || !self.real_edge(issue, at)
            || !self
                .mir
                .source_info(issue)
                .span
                .source_equal(self.mir.source_info(at).span)
        {
            return None;
        }
        let (temp, Rvalue::Ref(_, kind, place)) = self.assignment(issue)? else {
            return None;
        };
        let (&start, bd) = self
            .bwf
            .borrow_set
            .location_map()
            .get_index(*self.issues.get(&issue)?)?;
        if issue != start
            || temp.as_local() != Some(src.local)
            || place.as_local().is_none()
            || bd.assigned_place() != *temp
            || bd.borrowed_place() != *place
            || bd.kind() != *kind
            || !matches!(
                (mutable, kind),
                (false, BorrowKind::Shared)
                    | (
                        true,
                        BorrowKind::Mut {
                            kind: MutBorrowKind::Default
                        }
                    )
            )
        {
            return None;
        }
        let ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, m, inner) =
            self.written_pointer(issue)?.kind
        else {
            return None;
        };
        let source = self.named(*place)?;
        if m.is_mut() != mutable || self.pointer_spelling(inner.span)? != source.name {
            return None;
        }
        let ty::RawPtr(pointee, _) = *raw.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if self.tcx.erase_and_anonymize_regions(pointee)
            != self
                .tcx
                .erase_and_anonymize_regions(place.ty(self.mir, self.tcx).ty)
        {
            return None;
        }
        Some(Formation::ThroughReference {
            source,
            mutable,
            issue,
            loan: *self.issues.get(&issue)?,
            address: at,
            raw: PlaceId::new(self.tcx, raw),
            pointer: self.raw_type(raw.as_local()?)?,
            cast,
        })
    }

    fn direct_formation(
        &self,
        at: Location,
        dest: &Named,
        md: &MoveData<'tcx>,
    ) -> Option<Formation> {
        let (target, value) = self.assignment(at)?;
        let local = target.as_local()?;
        if dest.id != PlaceId::local(local)
            || dest.ty != Category::Value
            || !self.mir.local_decls[local].is_user_variable()
            || self.mir.source_info(at).span.from_expansion()
        {
            return None;
        }
        let ty = target.ty(self.mir, self.tcx).ty;
        if let Rvalue::Cast(
            CastKind::PointerCoercion(PointerCoercion::ReifyFnPointer(_), _),
            op,
            output,
        ) = value
        {
            if !matches!(ty.kind(), ty::FnPtr(..)) || ty != *output {
                return None;
            }
            let (def, _) = op.const_fn_def()?;
            if !def.is_local() || !matches!(self.tcx.def_kind(def), rustc_hir::def::DefKind::Fn) {
                return None;
            }
            let expr = self.written_pointer(at)?;
            let ExprKind::Path(ref path) = expr.kind else {
                return None;
            };
            let tables = self.tcx.typeck(expr.hir_id.owner.def_id);
            if tables.qpath_res(path, expr.hir_id).opt_def_id() != Some(def)
                || self
                    .tcx
                    .erase_and_anonymize_regions(tables.expr_ty_adjusted_opt(expr)?)
                    != self.tcx.erase_and_anonymize_regions(ty)
            {
                return None;
            }
            return Some(Formation::Item {
                function: self.pointer_spelling(expr.span)?,
                item: def.index.as_u32(),
            });
        }
        if !ty.is_raw_ptr() {
            return None;
        }
        let (address, raw, cast) = match value {
            Rvalue::RawPtr(..) => (at, *target, None),
            Rvalue::Cast(CastKind::PtrToPtr, Operand::Move(tmp), _)
            | Rvalue::Use(Operand::Move(tmp)) => {
                let l = tmp.as_local()?;
                let &[address] = self.definitions.get(&l)?.as_slice() else {
                    return None;
                };
                if self.mir.local_decls[l].is_user_variable()
                    || self.names.contains_key(&l)
                    || !self.independent_slot(l)
                    || address.successor_within_block() != at
                    || !self.real_edge(address, at)
                    || md.loc_map[at]
                        .iter()
                        .filter(|&&k| md.move_paths[md.moves[k].path].place == *tmp)
                        .count()
                        != 1
                {
                    return None;
                }
                let cast = match value {
                    Rvalue::Cast(_, _, out) if *out == ty => Some(self.raw_type(local)?),
                    Rvalue::Use(_)
                        if self
                            .tcx
                            .erase_and_anonymize_regions(tmp.ty(self.mir, self.tcx).ty)
                            == self.tcx.erase_and_anonymize_regions(ty) =>
                    {
                        None
                    }
                    _ => return None,
                };
                (address, *tmp, cast)
            }
            _ => return None,
        };
        let (slot, Rvalue::RawPtr(kind, p)) = self.assignment(address)? else {
            return None;
        };
        if *slot != raw {
            return None;
        }
        let ty::RawPtr(_, m) = *raw.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if !matches!(
            (kind, m),
            (RawPtrKind::Const, Mutability::Not) | (RawPtrKind::Mut, Mutability::Mut)
        ) {
            return None;
        }
        if p.as_local().is_some() && at == address {
            let ExprKind::AddrOf(rustc_hir::BorrowKind::Raw, by, inner) =
                self.written_pointer(address)?.kind
            else {
                return None;
            };
            let source = self.named(*p)?;
            if m != by || self.pointer_spelling(inner.span)? != source.name {
                return None;
            }
            return Some(Formation::Address {
                source,
                mutable: m.is_mut(),
            });
        }
        self.reference_pointer(address, raw, *p, m.is_mut(), cast)
    }

    pub(super) fn pointer_receipt(&self, p: &Proven, md: &MoveData<'tcx>) -> Option<Receipt> {
        let Fact::Store {
            dest,
            origin: None,
            stored: None,
            iterator: false,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(store)) = p.domain.witness else {
            return None;
        };
        let origin = self.direct_formation(store, dest, md)?;
        Some(Receipt {
            store,
            destination: dest.id.clone(),
            origin,
        })
    }
}
