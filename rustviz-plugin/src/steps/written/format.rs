//! One direct standard invocation is one public call. Check the two
//! generated super lets and the records made from the tuple in HIR.
use super::*;
use crate::steps::formatting::{self, Format, Invocation, Sink, Tokens};
use rustc_hir::def_id::DefId;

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

impl<'tcx> Reader<'_, 'tcx> {
    fn generated_call(
        &self,
        e: &hir::Expr<'tcx>,
    ) -> Check<(DefId, H<'tcx>, &'tcx [hir::Expr<'tcx>])> {
        let E::Call(f, args) = e.kind else {
            return Err((Call, e.span));
        };
        let E::Path(ref path) = f.kind else {
            return Err((Call, f.span));
        };
        let Res::Def(_, id) = self.types.qpath_res(path, f.hir_id) else {
            return Err((Call, f.span));
        };
        Ok((id, f, args))
    }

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

    fn package(
        &self,
        pack: H<'tcx>,
        inv: Invocation,
        tokens: &Tokens,
    ) -> Check<(Vec<Place>, Format)> {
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
        let mut places = vec![];
        for elem in *elements {
            let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, arg) = elem.kind else {
                return Err((Projection, elem.span));
            };
            if elem.span.ctxt() != ctx || !self.types.expr_adjustments(arg).is_empty() {
                return Err((Adjustment, arg.span));
            }
            let place = self.place(arg)?;
            if !formatting::operand(&self.bindings[place.slot].ty) {
                return Err((Type, arg.span));
            }
            places.push(place);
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
            if f.span.ctxt() != ctx || !paths_to(root, addresses) || ix >= places.len() {
                return Err((Projection, field.span));
            }
            // A count through &usize would need an extra dereference.
            // Its outer address need not live until the consumer.
            if op == rustc_span::sym::from_usize
                && self.bindings[places[ix].slot].ty != Kind::Value(Ground::Usize)
            {
                return Err((Adjustment, field.span));
            }
            if !used.insert((ix, op.to_string())) {
                return Err((Call, field.span));
            }
            form.records
                .push(tokens.record(self.file, ix, op, maker.span)?);
        }
        if used.iter().map(|(i, _)| *i).collect::<BTreeSet<_>>().len() != places.len() {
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
        Ok((places, form))
    }

    pub(super) fn format(&mut self, e: &hir::Expr<'tcx>) -> Check<Expr> {
        let inv = Invocation::read(self.cx, e.span)?;
        let site = self.file.written(inv.span)?;
        let tokens = Tokens::read(self.file, inv)?;
        if !self.bangs.remove(&tokens.bang) || !self.types.expr_adjustments(e).is_empty() {
            return Err((Expansion, inv.span));
        }
        let ty = kind(
            self.cx,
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
        if !tokens.accepts(args.iter().map(|p| p.token)) {
            return Err((Expansion, inv.span));
        }
        self.charge(tokens.path);
        // Captures can occur earlier in the template than explicit
        // arguments evaluated first. Give the group one completion row.
        *self.transfers.entry(site.last).or_default() += args.len();
        let definition = self.cx.def_path_str(inv.definition);
        Ok(Expr {
            site,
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
