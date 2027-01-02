//! A pattern has two orders. Reserve the names from left to right so
//! that columns and shadow numbers follow the page. Collect receipts
//! from the inside out. No new name is visible in the subject.
use super::*;
use hir::pat_util::EnumerateAndAdjustIterator;
use ty::adjustment::PatAdjust;

#[derive(Serialize)]
pub(in crate::steps) struct Unpack {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<Site>,
    pub subject: Place,
    pub bindings: Vec<Installation>,
}

#[derive(Serialize)]
pub(in crate::steps) struct Installation {
    pub slot: Slot,
    pub input: Expr,
}

// Reserve the columns where the names are written. Install
// the values only when the pattern has succeeded. In an if let
// the expression between the two can declare its own locals.
pub(super) struct Reserved {
    pub scope: Site,
    pub declared: Site,
    slots: std::ops::Range<Slot>,
}

struct SubjectPlace<'tcx> {
    base: Place,
    site: Site,
    ty: Ty<'tcx>,
    through: bool,
    path: Vec<usize>,
}

impl<'tcx> SubjectPlace<'tcx> {
    fn child(&self, tcx: TyCtxt<'tcx>, case: Option<usize>, i: usize, at: Span) -> Check<Self> {
        let child = crate::steps::whole::projected(tcx, self.ty, case, i).ok_or((Pattern, at))?;
        let mut path = self.path.clone();
        path.extend(case);
        path.push(i);
        Ok(Self {
            path,
            ty: child.ty,
            ..*self
        })
    }

    fn dereference(&mut self, at: Span) -> Check<()> {
        let ty::Ref(_, inner, _) = *self.ty.kind() else {
            return Err((Pattern, at));
        };
        if self.through || !self.path.is_empty() {
            return Err((Pattern, at));
        }
        self.ty = inner;
        self.through = true;
        Ok(())
    }
}

impl<'tcx> Reader<'_, 'tcx> {
    // A downcast is justified either by the enclosing decision
    // or by the sole constructor of the subject type.
    pub(super) fn variant(&self, p: &hir::Pat<'tcx>, raw: Ty<'tcx>) -> Check<Option<usize>> {
        let ty::Adt(d, _) = *raw.kind() else {
            return Ok(None);
        };
        if !d.is_enum() {
            return Ok(None);
        }
        let q = match p.kind {
            P::TupleStruct(ref q, ..) | P::Struct(ref q, ..) => q,
            _ => return Ok(None),
        };
        let index = match self.types.qpath_res(q, p.hir_id) {
            Res::Def(DefKind::Ctor(hir::def::CtorOf::Variant, _), id) => {
                d.variant_index_with_ctor_id(id)
            }
            Res::Def(DefKind::Variant, id) => d.variant_index_with_id(id),
            _ => return Err((Pattern, p.span)),
        };
        Ok(Some(index.index()))
    }

    fn open_case(
        &mut self,
        p: &hir::Pat<'tcx>,
        place: &SubjectPlace<'tcx>,
    ) -> Check<Option<usize>> {
        let Some(i) = self.variant(p, place.ty)? else {
            return Ok(None);
        };
        if !place.path.is_empty() {
            return Err((Pattern, p.span));
        }
        let slot = place.base.slot;
        let b = &mut self.bindings[slot];
        // Until the first actual selection this is an opaque sum,
        // so no previously assigned member index can be displaced.
        let mut binds = false;
        p.each_binding(|_, _, _, _| binds = true);
        if binds && b.members.is_empty() {
            b.members = crate::steps::whole::members(
                self.cx,
                self.types.hir_owner.def_id,
                place.ty,
                rustc_span::Symbol::intern(&b.name),
                p.span,
                true,
            )?;
            let change = &mut self.changes[slot];
            change.fields.resize(b.members.len(), change.last);
        }
        Ok(Some(i))
    }

    pub(super) fn unpack(
        &mut self,
        l: &hir::LetStmt<'tcx>,
        declared: Span,
        scope: Site,
    ) -> Check<Unpack> {
        let outside = || {
            if matches!(l.pat.kind, P::Struct(..)) {
                (FieldUse(FieldLimit::Pattern), l.pat.span)
            } else {
                (Pattern, l.pat.span)
            }
        };
        let init = l.init.ok_or_else(outside)?;
        if !matches!(init.kind,E::Path(hir::QPath::Resolved(_,p)) if matches!(p.res,Res::Local(_)))
            || !self.types.expr_adjustments(init).is_empty()
        {
            return Err(outside());
        }
        self.positions
            .require(init, Entry::Value(super::super::roles::Input::Finish))?;
        let subject = self.place(init)?;
        let names = self.reserve(l.pat, self.file.written(declared)?, scope)?;
        self.receipts(l.pat, init, subject, names)
    }

    pub(super) fn reserve(
        &mut self,
        pat: &hir::Pat<'tcx>,
        declared: Site,
        scope: Site,
    ) -> Check<Reserved> {
        let first = self.bindings.len();
        let mut result = Ok(());
        pat.walk_short(|p| {
            match p.kind {
                P::Or(_) if super::branches::binds(p) => result = Err((Pattern, p.span)),
                P::Binding(..) => result = self.declare(p, declared, scope).map(drop),
                _ => (),
            }
            result.is_ok()
        });
        result?;
        Ok(Reserved {
            scope,
            declared,
            slots: first..self.bindings.len(),
        })
    }

    pub(super) fn receipts(
        &mut self,
        pat: &hir::Pat<'tcx>,
        init: &hir::Expr<'tcx>,
        subject: Place,
        mut names: Reserved,
    ) -> Check<Unpack> {
        let place = SubjectPlace {
            base: subject,
            site: subject.arrival.unwrap_or(self.file.written(init.span)?),
            ty: self.types.expr_ty(init),
            through: matches!(init.kind, E::Unary(hir::UnOp::Deref, _)),
            path: vec![],
        };
        let mut bindings = vec![];
        self.walk_pattern(pat, place, &mut names.slots, &mut bindings)?;
        if names.slots.next().is_some() {
            return Err((Pattern, pat.span));
        }
        let mention = if bindings.is_empty() {
            self.charge(subject.token);
            Some(self.file.written(pat.span)?)
        } else {
            None
        };
        for b in &bindings {
            self.suppliers[b.slot] = self.supplier(&b.input);
            self.activate(b.slot);
        }
        Ok(Unpack {
            mention,
            subject,
            bindings,
        })
    }

    fn walk_pattern(
        &mut self,
        p: &hir::Pat<'tcx>,
        mut place: SubjectPlace<'tcx>,
        slots: &mut std::ops::Range<Slot>,
        bindings: &mut Vec<Installation>,
    ) -> Check<()> {
        source(self.cx, p.hir_id, p.span)?;
        if let Some(adjustments) = self.types.pat_adjustments().get(p.hir_id) {
            for a in adjustments {
                if a.kind != PatAdjust::BuiltinDeref || a.source != place.ty {
                    return Err((Pattern, p.span));
                }
                place.dereference(p.span)?;
            }
        }
        match p.kind {
            P::Binding(_, id, _, inner) => {
                let slot = slots.next().ok_or((Pattern, p.span))?;
                if self.locals.get(&id) != Some(&slot) {
                    return Err((Pattern, p.span));
                }
                if let Some(child) = inner {
                    self.walk_pattern(
                        child,
                        SubjectPlace {
                            path: place.path.clone(),
                            ..place
                        },
                        slots,
                        bindings,
                    )?;
                }
                let input = self.pattern_input(p, slot, place)?;
                bindings.push(Installation { slot, input });
            }
            P::Struct(_, fields, _) => {
                let case = self.open_case(p, &place)?;
                for f in fields {
                    source(self.cx, f.hir_id, f.span)?;
                    let index = self.types.field_index(f.hir_id).index();
                    let child = place.child(self.cx, case, index, f.span)?;
                    self.walk_pattern(f.pat, child, slots, bindings)?;
                }
            }
            P::Tuple(parts, gap) | P::TupleStruct(_, parts, gap) => {
                let case = self.open_case(p, &place)?;
                let width = match *place.ty.kind() {
                    ty::Tuple(items) => items.len(),
                    ty::Adt(def, _) if case.is_some() => {
                        def.variants().raw[case.unwrap()].fields.len()
                    }
                    ty::Adt(def, _) if def.is_struct() => def.non_enum_variant().fields.len(),
                    _ => return Err((Pattern, p.span)),
                };
                if parts.len() > width {
                    return Err((Pattern, p.span));
                }
                for (i, item) in parts.iter().enumerate_and_adjust(width, gap) {
                    let child = place.child(self.cx, case, i, item.span)?;
                    self.walk_pattern(item, child, slots, bindings)?;
                }
            }
            P::Ref(child, hir::Pinnedness::Not, _)
                if !self.types.skipped_ref_pats().contains(p.hir_id) =>
            {
                place.dereference(p.span)?;
                self.walk_pattern(child, place, slots, bindings)?;
            }
            P::Wild => {}
            P::Or(_)
                if place.base.arrival.is_some()
                    && place.path.is_empty()
                    && !super::branches::binds(p) => {}
            P::Expr(_) | P::Range(..) if place.base.arrival.is_some() && place.path.is_empty() => {}
            _ => return Err((Pattern, p.span)),
        }
        Ok(())
    }

    fn pattern_input(
        &mut self,
        p: &hir::Pat<'tcx>,
        slot: Slot,
        place: SubjectPlace<'tcx>,
    ) -> Check<Expr> {
        let SubjectPlace {
            base: source,
            ty: raw,
            through,
            path,
            site,
        } = place;
        let target = &self.bindings[slot];
        let source = source.supplying(target.token);
        let ty = target.ty.clone();
        let owner = &self.bindings[source.slot];
        let selected = kind(self.cx, self.file, self.types.hir_owner.def_id, raw, p.span)?;
        let field = if path.is_empty() {
            None
        } else {
            let index = owner.members.index_of(&path).ok_or((Pattern, p.span))?;
            let member = &owner.members[index];
            let measured = self.file.snippet(source.token).len() + 1 + member.name.len();
            if measured > Selection::MAX_BYTES {
                return Err((SelectionLimit(measured), p.span));
            }
            Some(Selection {
                token: target.token,
                path,
                prefix: vec![],
                index,
                spelling: member.name.clone(),
                definition: member.definition,
                ty: selected.clone(),
            })
        };
        let mode = self
            .types
            .pat_binding_modes()
            .get(p.hir_id)
            .ok_or((Pattern, p.span))?;
        let form = match mode.0 {
            hir::ByRef::No if ty == selected => {
                self.charge(source.date());
                if through {
                    if ty.moves() || ty.is_reference() {
                        return Err((Pattern, p.span));
                    }
                    Form::Load { source, field }
                } else {
                    Form::Read { source, field }
                }
            }
            hir::ByRef::Yes(hir::Pinnedness::Not, m) => {
                if !matches!(*self.types.pat_ty(p).kind(), ty::Ref(_,t,q) if t==raw && q==m) {
                    return Err((Pattern, p.span));
                }
                let kind = if m.is_mut() {
                    if !through {
                        self.exposed.insert(source.slot);
                        self.changes[source.slot]
                            .write(&owner.members, field.as_ref().map(|f| f.index));
                    }
                    BorrowKind::Mutable
                } else {
                    BorrowKind::Shared
                };
                self.loan(source, field, Access { kind, through }, None, &ty, p.span)?
            }
            _ => return Err((Pattern, p.span)),
        };
        Ok(Expr {
            site,
            ungrouped: source.date(),
            ty,
            form,
        })
    }
}
