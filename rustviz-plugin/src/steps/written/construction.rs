//! Whole expressions with explicit inputs. Resolve constructors as
//! names, never by the spelling of Some or the syntax of a call.
use super::*;
use crate::steps::history::{Constructor, Literal};
use rustc_hir::def::CtorKind;
use rustc_span::BytePos;

impl<'tcx> Reader<'_, 'tcx> {
    // The comma belongs to the tuple. A macro's call site need
    // not include grouping parentheses around the first argument.
    // Peel those pairs, keeping the tuple's own opening token.
    fn parenthesis(&self, e: &hir::Expr<'_>, first: &hir::Expr<'_>) -> Check<Site> {
        let first = first.span.source_callsite();
        let before = e.span.with_hi(first.lo());
        let after = e.span.with_lo(first.hi());
        let mut opens = Vec::new();
        let mut at = before.lo();
        for t in tokenize(
            self.file.snippet(self.file.written(before)?),
            FrontmatterAllowed::No,
        ) {
            let end = at + BytePos(t.len);
            match t.kind {
                K::OpenParen => opens.push(before.with_lo(at).with_hi(end)),
                K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
                _ => return Err((MissingSource, before)),
            }
            at = end;
        }
        for t in tokenize(
            self.file.snippet(self.file.written(after)?),
            FrontmatterAllowed::No,
        ) {
            match t.kind {
                K::CloseParen => {
                    opens.pop().ok_or((MissingSource, after))?;
                }
                K::Comma => {
                    return self
                        .file
                        .written(opens.pop().ok_or((MissingSource, before))?)
                }
                K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
                _ => break,
            }
        }
        Err((MissingSource, e.span))
    }

    // Only the field result needs a distinct constant witness. Look
    // through tail blocks without re-evaluating their statements.
    fn constant(&self, field: &hir::Expr<'tcx>, value: &Expr) -> Check<Option<(Constant, usize)>> {
        let mut e = field;
        let mut last = value.site.last;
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
            let owner = self.types.hir_owner.def_id;
            let env = ty::TypingEnv::non_body_analysis(self.cx, owner);
            let bits = self
                .cx
                .at(e.span)
                .lit_to_const(ty::LitToConstInput {
                    lit,
                    ty: Some(ty),
                    neg,
                })
                .and_then(|n| n.try_to_bits(self.cx, env))
                .ok_or((Expression, e.span))?;
            let ty = kind(self.cx, owner, ty, e.span)?;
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

    fn ingredient(
        &mut self,
        index: usize,
        written: Option<&hir::ExprField<'_>>,
        arg: &hir::Expr<'tcx>,
        expected: Ty<'tcx>,
    ) -> Check<Ingredient> {
        if self.types.expr_ty(arg) != expected {
            return Err((Type, arg.span));
        }
        let (name, label) = if let Some(w) = written {
            source(self.cx, w.hir_id, w.span)?;
            (
                Some(w.ident.name.to_string()),
                Some(self.file.written(w.ident.span)?),
            )
        } else {
            (None, None)
        };
        // The input will be marked at its own delivery. A silent read
        // need not last through a different field evaluated later.
        let value = self.expr(arg, Use::Field)?;
        self.charge(value.site);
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

    pub(super) fn construction(&mut self, e: &hir::Expr<'tcx>) -> Check<Form> {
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
            // A forwarding macro can leave the inner name with its
            // original site. Check for a remaining invocation before
            // relying on the tokens around the first expression.
            if self.bangs.range(e.span.lo()..e.span.hi()).next().is_some() {
                return Err((Expansion, e.span));
            }
            let shape = Shape {
                head: self.parenthesis(e, &args[0])?,
                constructor: Constructor::Tuple,
            };
            return Ok(Form::Build { shape, fields });
        }

        let ty::Adt(d, params) = *ty.kind() else {
            return Err(bad);
        };
        if !d.did().is_local() && Some(d.did()) != self.cx.lang_items().option_type() {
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
                name: def.name.to_string(),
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
