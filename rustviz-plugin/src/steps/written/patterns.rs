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

struct SubjectPlace<'tcx> {
    base: Place,
    site: Site,
    ty: Ty<'tcx>,
    through: bool,
    path: Vec<usize>,
}

impl<'tcx> SubjectPlace<'tcx> {
    fn child(&self, tcx: TyCtxt<'tcx>, i: usize, at: Span) -> Check<Self> {
        let child = crate::steps::whole::component(tcx, self.ty, i).ok_or((Pattern, at))?;
        let mut path = self.path.clone();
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
        self.receipts(l.pat, init, subject, self.file.written(declared)?, scope)
    }

    pub(super) fn receipts(
        &mut self,
        pat: &hir::Pat<'tcx>,
        init: &hir::Expr<'tcx>,
        subject: Place,
        declared: Site,
        scope: Site,
    ) -> Check<Unpack> {
        let place = SubjectPlace {
            base: subject,
            site: subject.arrival.unwrap_or(self.file.written(init.span)?),
            ty: self.types.expr_ty(init),
            through: false,
            path: vec![],
        };
        let mut bindings = vec![];
        self.walk_pattern(pat, place, declared, scope, &mut bindings)?;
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
        declared: Site,
        scope: Site,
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
            P::Binding(_, _, _, inner) => {
                let slot = self.declare(p, declared, scope)?;
                if let Some(child) = inner {
                    self.walk_pattern(
                        child,
                        SubjectPlace {
                            path: place.path.clone(),
                            ..place
                        },
                        declared,
                        scope,
                        bindings,
                    )?;
                }
                let input = self.pattern_input(p, slot, place)?;
                bindings.push(Installation { slot, input });
            }
            P::Struct(_, fields, _) => {
                for f in fields {
                    source(self.cx, f.hir_id, f.span)?;
                    let index = self.types.field_index(f.hir_id).index();
                    let child = place.child(self.cx, index, f.span)?;
                    self.walk_pattern(f.pat, child, declared, scope, bindings)?;
                }
            }
            P::Tuple(parts, gap) | P::TupleStruct(_, parts, gap) => {
                let width = match *place.ty.kind() {
                    ty::Tuple(items) => items.len(),
                    ty::Adt(def, _) if def.is_struct() => def.non_enum_variant().fields.len(),
                    _ => return Err((Pattern, p.span)),
                };
                if parts.len() > width {
                    return Err((Pattern, p.span));
                }
                for (i, item) in parts.iter().enumerate_and_adjust(width, gap) {
                    let child = place.child(self.cx, i, item.span)?;
                    self.walk_pattern(item, child, declared, scope, bindings)?;
                }
            }
            P::Ref(child, hir::Pinnedness::Not, _)
                if !self.types.skipped_ref_pats().contains(p.hir_id) =>
            {
                place.dereference(p.span)?;
                self.walk_pattern(child, place, declared, scope, bindings)?;
            }
            P::Wild => {}
            P::Expr(_) if place.base.arrival.is_some() => {}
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
