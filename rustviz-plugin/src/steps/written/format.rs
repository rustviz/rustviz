//! One direct standard invocation is one public call. Check the two
//! generated super lets and the records made from the tuple in HIR.
use super::*;
use crate::steps::formatting::{self, Format, Invocation, Sink, Tokens};

type H<'a> = &'a hir::Expr<'a>;

fn paths_to(e: H<'_>, target: hir::HirId) -> bool {
    matches!(e.kind,E::Path(hir::QPath::Resolved(None,p)) if p.res==Res::Local(target))
}

fn generated<'tcx>(stmt: &hir::Stmt<'tcx>) -> Check<(hir::HirId, H<'tcx>)> {
    let S::Let(l) = stmt.kind else {
        return Err((Expansion, stmt.span));
    };
    let (P::Binding(_, id, _, None), Some(init), Some(_), None) =
        (l.pat.kind, l.init, l.super_, l.els)
    else {
        return Err((Expansion, stmt.span));
    };
    Ok((id, init))
}

impl FormatInput {
    // Captures run last even if spelled first. Leave consecutive
    // final addresses at completion. An earlier name is already
    // borrowed during a subsequent call, even in an argument block.
    // A private address costs one unit where its call finishes.
    pub(in crate::steps) fn scheduled(
        args: &[Self],
        finish: usize,
    ) -> impl Iterator<Item = (&Self, usize)> {
        let last = args
            .iter()
            .rposition(|a| matches!(a, Self::Scalar(_)))
            .unwrap_or(0);
        args.iter().enumerate().map(move |(i, arg)| {
            let row = match arg {
                Self::Address { source, .. } if i < last => source.token.first,
                Self::Address { .. } => finish,
                Self::Scalar(x) => x.site.last,
            };
            (arg, row)
        })
    }
}

impl<'tcx> Reader<'_, 'tcx> {
    fn sink(&self, e: &hir::Expr<'tcx>, inv: Invocation) -> Check<H<'tcx>> {
        let call = if inv.sink == Sink::String {
            let (d, f, args) = self.generated_call(e)?;
            let [hir::Expr {
                kind: E::Block(b, None),
                ..
            }] = args
            else {
                return Err((Call, e.span));
            };
            if !inv.consume(self.cx, d, true)
                || f.span.ctxt().outer_expn() != inv.emitter
                || !b.stmts.is_empty()
            {
                return Err((Call, e.span));
            }
            b.expr.ok_or((Call, e.span))?
        } else {
            let E::Block(b, None) = e.kind else {
                return Err((Block, e.span));
            };
            let [hir::Stmt {
                kind: S::Semi(sink),
                ..
            }] = b.stmts
            else {
                return Err((Call, e.span));
            };
            if b.expr.is_some() {
                return Err((Call, e.span));
            }
            *sink
        };
        let (d, f, args) = self.generated_call(call)?;
        let [pack] = args else {
            return Err((Call, e.span));
        };
        if !inv.consume(self.cx, d, false) || f.span.ctxt().outer_expn() != inv.emitter {
            return Err((Call, e.span));
        }
        Ok(pack)
    }

    fn selected(&self, e: H<'tcx>) -> Check<FormatInput> {
        let E::Field(base, name) = e.kind else {
            unreachable!()
        };
        let why = || self.field_limit(e);
        self.plain(e)?;
        if !self.types.expr_adjustments(base).is_empty()
            || !matches!(base.kind, E::Path(hir::QPath::Resolved(_, p)) if matches!(p.res, Res::Local(_)))
        {
            return Err(why());
        }
        let source = self.place(base)?;
        let ty::Adt(def, args) = *self.types.expr_ty(base).kind() else {
            return Err(why());
        };
        if !def.is_struct()
            || !def.did().is_local()
            || name.name.as_str().starts_with(|c: char| c.is_ascii_digit())
        {
            return Err(why());
        }
        let index = self.types.field_index(e.hir_id);
        let member = def
            .non_enum_variant()
            .fields
            .get(index)
            .ok_or((Projection, e.span))?;
        let actual = self.types.expr_ty(e);
        if member.name != name.name || member.ty(self.cx, args) != actual {
            return Err((Projection, e.span));
        }
        let ty = kind(
            self.cx,
            self.file,
            self.types.hir_owner.def_id,
            actual,
            e.span,
        )?;
        if ty.is_reference() {
            return Err((Type, e.span));
        }
        let token = self.file.written(name.span)?;
        let measured = self.file.snippet(source.token).len() + 1 + self.file.snippet(token).len();
        if measured > Selection::MAX_BYTES {
            return Err((SelectionLimit(measured), e.span));
        }
        Ok(FormatInput::Address {
            source,
            field: Some(Selection {
                definition: member.did.index.as_u32(),
                index: index.index(),
                token,
                spelling: self.file.snippet(token).to_owned(),
                ty,
            }),
        })
    }

    fn package(
        &mut self,
        pack: H<'tcx>,
        inv: Invocation,
        tokens: &Tokens,
    ) -> Check<(Vec<FormatInput>, Format)> {
        let mut form = Format {
            template: tokens.template,
            records: vec![],
            bytes: 0,
        };
        if let E::Call(..) = pack.kind {
            let (d, f, args) = self.generated_call(pack)?;
            inv.arguments(self.cx, f.span)?;
            let [hir::Expr {
                kind: E::Lit(l), ..
            }] = args
            else {
                return Err((Call, pack.span));
            };
            let rustc_ast::LitKind::Str(text, _) = l.node else {
                return Err((Type, l.span));
            };
            if formatting::constructor(self.cx, d, false) != Some(rustc_span::sym::from_str) {
                return Err((Call, f.span));
            }
            form.bytes = text.as_str().len();
            return Ok((vec![], form));
        }
        let E::Block(b, None) = pack.kind else {
            return Err((Expansion, pack.span));
        };
        let ctx = inv.arguments(self.cx, b.span)?;
        let [tuple, array] = b.stmts else {
            return Err((Expansion, b.span));
        };
        let (addresses, t) = generated(tuple)?;
        let (records, a) = generated(array)?;
        let (E::Tup(elements), E::Array(makers)) = (&t.kind, &a.kind) else {
            return Err((Expansion, b.span));
        };
        if elements.is_empty() || t.span.ctxt() != ctx || a.span.ctxt() != ctx {
            return Err((Expansion, b.span));
        }
        let mut inputs = vec![];
        let mut selection = None;
        for elem in *elements {
            let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, arg) = elem.kind else {
                return Err((Projection, elem.span));
            };
            if elem.span.ctxt() != ctx || !self.types.expr_adjustments(arg).is_empty() {
                return Err((Adjustment, arg.span));
            }
            // An address of a field may wait only for more addresses.
            inputs.push(match arg.kind {
                E::Path(..) => FormatInput::Address {
                    source: self.place(arg)?,
                    field: None,
                },
                E::Field(..) if !arg.span.from_expansion() => {
                    selection = Some(arg.span);
                    self.selected(arg)?
                }
                E::Call(..) | E::MethodCall(..) if !arg.span.from_expansion() => {
                    if let Some(at) = selection {
                        return Err((FieldUse(FieldLimit::BeforeCall), at));
                    }
                    // Recover only original expressions inside this
                    // expansion. A second bang needs a separate proof.
                    if self
                        .bangs
                        .range(arg.span.lo()..arg.span.hi())
                        .next()
                        .is_some()
                    {
                        return Err((Expansion, arg.span));
                    }
                    let value = self.expr(arg, Use::Argument)?;
                    if value.ty.is_reference()
                        || value.ty.marked_result()
                        || !matches!(value.form, Form::Call { .. })
                    {
                        return Err((Type, arg.span));
                    }
                    FormatInput::Scalar(Box::new(value))
                }
                _ => return Err((Expansion, inv.span)),
            });
        }
        let mut used = BTreeSet::new();
        for maker in *makers {
            let (d, f, args) = self.generated_call(maker)?;
            let op = formatting::constructor(self.cx, d, true).ok_or((Call, f.span))?;
            let [field] = args else {
                return Err((Call, f.span));
            };
            let E::Field(root, i) = field.kind else {
                return Err((Projection, field.span));
            };
            let ix = i
                .name
                .as_str()
                .parse::<usize>()
                .map_err(|_| (Projection, i.span))?;
            if f.span.ctxt() != ctx || !paths_to(root, addresses) || ix >= inputs.len() {
                return Err((Projection, field.span));
            }
            // A count through &usize would need an extra dereference.
            // Its outer address need not live until the consumer.
            let ty = match &inputs[ix] {
                FormatInput::Address { source, field } => field
                    .as_ref()
                    .map_or(&self.bindings[source.slot].ty, |f| &f.ty),
                FormatInput::Scalar(e) => &e.ty,
            };
            if op == rustc_span::sym::from_usize && *ty != Kind::Value(Ground::Usize) {
                return Err((Adjustment, field.span));
            }
            if !used.insert((ix, op.to_string())) {
                return Err((Call, field.span));
            }
            form.records
                .push(tokens.record(self.file, ix, op, maker.span)?);
        }
        if used.iter().map(|(i, _)| *i).collect::<BTreeSet<_>>().len() != inputs.len() {
            return Err((Call, a.span));
        }
        let Some(hir::Expr {
            kind: E::Block(unsafe_block, None),
            ..
        }) = b.expr
        else {
            return Err((Block, b.span));
        };
        if !unsafe_block.stmts.is_empty()
            || !matches!(
                unsafe_block.rules,
                hir::BlockCheckMode::UnsafeBlock(hir::UnsafeSource::CompilerGenerated)
            )
        {
            return Err((Block, b.span));
        }
        let (d, f, args) = self.generated_call(unsafe_block.expr.ok_or((Call, b.span))?)?;
        let [hir::Expr {
            kind: E::Lit(bytes),
            ..
        }, hir::Expr {
            kind: E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, arr),
            ..
        }] = args
        else {
            return Err((Call, f.span));
        };
        let rustc_ast::LitKind::ByteStr(data, _) = bytes.node else {
            return Err((Type, bytes.span));
        };
        if f.span.ctxt() != ctx
            || formatting::constructor(self.cx, d, false) != Some(rustc_span::sym::new)
            || !paths_to(arr, records)
        {
            return Err((Call, f.span));
        }
        form.bytes = data.as_byte_str().len();
        Ok((inputs, form))
    }

    pub(super) fn format(&mut self, e: &hir::Expr<'tcx>, inv: Invocation) -> Check<Expr> {
        let site = self.file.written(inv.span)?;
        let tokens = Tokens::read(self.file, inv)?;
        if !self.bangs.remove(&tokens.bang) || !self.types.expr_adjustments(e).is_empty() {
            return Err((Expansion, inv.span));
        }
        let ty = kind(
            self.cx,
            self.file,
            self.types.hir_owner.def_id,
            self.types.expr_ty(e),
            e.span,
        )?;
        if ty
            != if inv.sink == Sink::String {
                Kind::STRING
            } else {
                Kind::UNIT
            }
        {
            return Err((Type, e.span));
        }
        let pack = self.sink(e, inv)?;
        let (args, format) = self.package(pack, inv, &tokens)?;
        if !tokens.accepts(&args) {
            return Err((Expansion, inv.span));
        }
        self.charge(tokens.path);
        for (_, row) in FormatInput::scheduled(&args, site.last) {
            *self.transfers.entry(row).or_default() += 1;
        }
        let definition = self.cx.def_path_str(inv.definition);
        Ok(Expr {
            site,
            ungrouped: site,
            ty,
            form: Form::Format {
                path: tokens.path,
                definition,
                args,
                format,
            },
        })
    }
}
