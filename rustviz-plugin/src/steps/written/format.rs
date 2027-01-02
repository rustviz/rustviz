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
            .rposition(|a| matches!(a, Self::Produced(_)))
            .unwrap_or(0);
        args.iter().enumerate().map(move |(i, arg)| {
            let row = match arg {
                Self::Variable(p) if i < last => p.token.first,
                Self::Variable(_) => finish,
                Self::Produced(x) => x.site.last,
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

    pub(super) fn shared_inputs(
        &mut self,
        elements: &'tcx [hir::Expr<'tcx>],
        ctx: rustc_span::SyntaxContext,
        span: Span,
    ) -> Check<Vec<FormatInput>> {
        let mut inputs = vec![];
        for (index, elem) in elements.iter().enumerate() {
            let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, arg) = elem.kind else {
                return Err((Projection, elem.span));
            };
            if elem.span.ctxt() != ctx || !self.types.expr_adjustments(arg).is_empty() {
                return Err((Adjustment, arg.span));
            }
            // The generated & either borrows the slot itself (even
            // for a pointer) or materializes a computed result.
            let base = self.pending.len();
            let after = self.later_delivery;
            self.later_delivery |= index + 1 < elements.len();
            inputs.push(match arg.kind {
                E::Path(..) if !self.closed_product(arg) => FormatInput::Variable(self.place(arg)?),
                E::Index(..) => FormatInput::Produced(Box::new(self.indexed_place(arg)?)),
                E::Block(_, None)
                | E::If(..)
                | E::Match(..)
                | E::Lit(_)
                | E::Path(..)
                | E::Call(..)
                | E::MethodCall(..)
                | E::Binary(..)
                | E::AddrOf(..)
                | E::Unary(hir::UnOp::Neg | hir::UnOp::Not, _)
                | E::Tup(..)
                | E::Struct(..) => {
                    let mut tail = arg;
                    while let E::Block(b, None) = tail.kind {
                        tail = b.expr.ok_or((Type, b.span))?;
                    }
                    let promoted = tail.hir_id != arg.hir_id && self.closed_field(tail);
                    let mut value = if promoted {
                        self.expr_in(arg, Some(Use::Promoted))?
                    } else {
                        self.value_under_address(arg)?
                    };
                    if promoted || matches!(value.form, Form::Literal(_)) {
                        value = Expr {
                            site: value.site,
                            ungrouped: value.ungrouped,
                            ty: value.ty.clone(),
                            form: Form::Calculate {
                                op: Operator::Literal,
                                args: vec![value],
                            },
                        };
                    }
                    if value.ty.is_mutable_reference()
                        || !(matches!(
                            value.form,
                            Form::Choose { .. } | Form::Block(_) | Form::Mention { .. }
                        ) || matches!(
                            value.form,
                            Form::Call { .. }
                                | Form::Borrow { .. }
                                | Form::Calculate { .. }
                                | Form::Build { .. }
                                | Form::Format { .. }
                        ))
                    {
                        return Err((Type, arg.span));
                    }
                    FormatInput::Produced(Box::new(value))
                }
                _ => return Err((Expansion, span)),
            });
            // Every argument is already in its own place at the
            // generated address. A later input cannot change that copy.
            self.later_delivery = after;
            self.finish(base)?;
        }
        Ok(inputs)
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
            inlined: vec![],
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
            if formatting::constructor(self.cx, d, false) != Some(tokens.plain()) {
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
        let inputs = self.shared_inputs(elements, ctx, inv.span)?;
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
                FormatInput::Variable(p) => &self.bindings[p.slot].ty,
                FormatInput::Produced(e) => &e.ty,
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
        if !self.bangs.remove(&tokens.bang) {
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
        let (args, mut format) = self.package(pack, inv, &tokens)?;
        format.inlined = tokens
            .partition(
                self.file,
                args.iter().map(|arg| match arg {
                    FormatInput::Variable(p) => (p.token, false),
                    FormatInput::Produced(e) => (e.site, true),
                }),
            )
            .ok_or((Expansion, inv.span))?;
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
                format: formatting::Consumer::Print(format),
            },
        })
    }
}
