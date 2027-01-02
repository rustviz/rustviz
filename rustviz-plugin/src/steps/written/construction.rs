//! Whole expressions with explicit inputs. Resolve constructors as
//! names, never by the spelling of Some or the syntax of a call.
use super::*;
use crate::steps::history::{Constructor, Literal};
use rustc_hir::def::CtorKind;

impl<'tcx> Reader<'_, 'tcx> {
    // Only the field result needs a distinct constant witness. Look
    // through tail blocks without re-evaluating their statements.
    fn constant(&self, field: &hir::Expr<'tcx>, value: &Expr) -> Check<Option<(Constant, usize)>> {
        let mut e = field;
        let mut last = value.ungrouped.last;
        if let Form::Literal(token) = &value.form {
            last = token.first;
        }
        let (site, value) = loop {
            // A checked macro is a producer, even if the expanded
            // expression is a block with an implicit unit result.
            if e.span.from_expansion() {
                return Ok(None);
            }
            let site = self.file.written(e.span)?;
            let (lit, neg) = match e.kind {
                E::Block(b, _) => match b.expr {
                    Some(tail) => {
                        e = tail;
                        continue;
                    }
                    None => break (self.file.written(b.span)?, Literal::ImplicitUnit),
                },
                E::Tup([]) => break (site, Literal::Unit),
                E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, target)
                    if self.closed(target) =>
                {
                    break (site, Literal::Address(value.ty.clone()))
                }
                E::Assign(..) | E::AssignOp(..) => break (site, Literal::ImplicitUnit),
                E::Lit(lit) => (lit.node, false),
                E::Unary(
                    hir::UnOp::Neg,
                    hir::Expr {
                        kind: E::Lit(lit), ..
                    },
                ) => (lit.node, true),
                _ => return Ok(None),
            };
            let ty = self.types.expr_ty(e);
            if let rustc_ast::LitKind::Str(text, _) = lit {
                if neg || !matches!(ty.kind(), ty::Ref(_, text, m) if text.is_str() && !m.is_mut())
                {
                    return Err((Type, e.span));
                }
                break (site, Literal::Text(text.as_str().to_owned()));
            }
            let owner = self.types.hir_owner.def_id;
            let bits = self.bits(lit, ty, neg, e.span)?;
            let ty = kind(self.cx, self.file, owner, ty, e.span)?;
            break (
                site,
                Literal::Scalar {
                    ty,
                    bits: format!("{bits:x}"),
                },
            );
        };
        Ok(Some((Constant { site, value }, last)))
    }

    pub(super) fn ingredient(
        &mut self,
        index: usize,
        written: Option<&hir::ExprField<'_>>,
        arg: &hir::Expr<'tcx>,
        expected: Ty<'tcx>,
    ) -> Check<Ingredient> {
        if self.types.expr_ty(arg) != expected
            && !(self.types.expr_ty_adjusted(arg) == expected && self.string_slice(arg))
        {
            return Err((Type, arg.span));
        }
        let (name, label) = if let Some(w) = written {
            source(self.cx, w.hir_id, w.span)?;
            let label = self.file.written(w.ident.span)?;
            (Some(self.file.snippet(label).to_owned()), Some(label))
        } else {
            (None, None)
        };
        // Only a producer with no transfer charge of its own
        // needs another unit here. A bare literal has no mark.
        let value = self.expr_in(arg, Some(Use::Field))?;
        let charged = match &value.form {
            Form::Slice(inner) => &inner.form,
            other => other,
        };
        if matches!(
            charged,
            Form::Choose { .. }
                | Form::Block(_)
                | Form::Calculate { .. }
                | Form::Assign { .. }
                | Form::Update { .. }
        ) {
            self.charge(value.site);
        }
        let field = Field {
            index,
            name,
            label,
            expression: value.site,
        };
        let constant = self.constant(arg, &value)?;
        Ok(Ingredient {
            field,
            value,
            constant,
        })
    }

    pub(super) fn construction(&mut self, e: &hir::Expr<'tcx>, ungrouped: Site) -> Check<Form> {
        let bad = (Expression, e.span);
        let ty = self.types.expr_ty(e);
        let site = self.file.written(e.span)?;
        *self.transfers.entry(site.last).or_default() += 1;
        if let (E::Tup(args), ty::Tuple(types)) = (e.kind, ty.kind()) {
            if args.is_empty() || args.len() != types.len() {
                return Err(bad);
            }
            let fields = args
                .iter()
                .zip(types.iter())
                .enumerate()
                .map(|(index, (arg, ty))| self.ingredient(index, None, arg, ty))
                .collect::<Check<_>>()?;
            // A forwarding macro can leave an operand with its original
            // site. Require every invocation to be accounted for.
            if self.bangs.range(e.span.lo()..e.span.hi()).next().is_some() {
                return Err((Expansion, e.span));
            }
            let shape = Shape {
                head: self
                    .file
                    .range(ungrouped.start, ungrouped.start + 1)
                    .ok_or(bad)?,
                constructor: Constructor::Tuple,
            };
            return Ok(Form::Build { shape, fields });
        }

        let ty::Adt(d, params) = *ty.kind() else {
            return Err(bad);
        };
        if !d.did().is_local()
            && Some(d.did()) != self.cx.lang_items().option_type()
            && !self
                .cx
                .is_diagnostic_item(rustc_span::Symbol::intern("Result"), d.did())
        {
            return Err(bad);
        }
        let (path, at, args, record) = match e.kind {
            E::Path(ref q) => (q, e, None, None),
            E::Call(
                f @ hir::Expr {
                    kind: E::Path(ref q),
                    ..
                },
                args,
            ) => (q, f, Some(args), None),
            E::Struct(q, fields, hir::StructTailExpr::None) => (q, e, None, Some(fields)),
            _ => return Err(bad),
        };
        let res = self.types.qpath_res(path, at.hir_id);
        let this_struct = |parent: rustc_hir::def_id::DefId| {
            d.is_struct()
                && parent
                    == self
                        .cx
                        .local_parent(self.types.hir_owner.def_id)
                        .to_def_id()
                && self
                    .cx
                    .type_of(parent)
                    .instantiate_identity()
                    .skip_norm_wip()
                    == ty
        };
        let variant = match res {
            Res::Def(DefKind::Ctor(_, k), id)
                if record.is_none() && (k == CtorKind::Fn) == args.is_some() =>
            {
                d.variant_index_with_ctor_id(id)
            }
            // HIR retains the impl that introduced Self. Require
            // the exact local struct and constructor shape.
            Res::SelfCtor(parent)
                if record.is_none()
                    && this_struct(parent)
                    && d.non_enum_variant()
                        .ctor
                        .is_some_and(|(k, _)| (k == CtorKind::Fn) == args.is_some()) =>
            {
                rustc_abi::FIRST_VARIANT
            }
            Res::SelfTyAlias {
                alias_to,
                is_trait_impl: false,
            } if record.is_some() && this_struct(alias_to) => rustc_abi::FIRST_VARIANT,
            Res::Def(DefKind::Variant, id) if record.is_some() && d.is_enum() => {
                d.variant_index_with_id(id)
            }
            Res::Def(DefKind::Struct | DefKind::TyAlias, _)
                if record.is_some() && d.is_struct() =>
            {
                rustc_abi::FIRST_VARIANT
            }
            _ => return Err(bad),
        };
        let def = d.variant(variant);
        let constructor = if d.is_enum() {
            Constructor::Variant {
                index: variant.index(),
                name: crate::steps::whole::spelling(self.cx, def.def_id, def.name),
            }
        } else {
            Constructor::Struct
        };
        let head = self.file.written(path.span())?;
        let shape = Shape { head, constructor };
        let mut fields = vec![];
        if let Some(named) = record {
            let mut seen = BTreeSet::new();
            for item in named {
                let i = self.types.field_index(item.hir_id);
                let f = def.fields.get(i).ok_or(bad)?;
                if item.ident.name != f.name || !seen.insert(i) {
                    return Err(bad);
                }
                fields.push(self.ingredient(
                    i.index(),
                    Some(item),
                    item.expr,
                    f.ty(self.cx, params),
                )?);
            }
        } else if let Some(args) = args {
            for (i, arg) in args.iter().enumerate() {
                let f = def.fields.raw.get(i).ok_or(bad)?;
                fields.push(self.ingredient(i, None, arg, f.ty(self.cx, params))?);
            }
        }
        if fields.len() != def.fields.len() {
            return Err(bad);
        }
        Ok(Form::Build { shape, fields })
    }
}
