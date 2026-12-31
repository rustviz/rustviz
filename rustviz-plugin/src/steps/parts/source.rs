//! Start with resolved HIR identities. Source membership does not
//! consult the existence of move paths, issues or surviving Drops.
use super::*;
use rustc_hir::{self as hir, def::Res, ExprKind as E, PatKind as P};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_middle::ty::{self, Ty, TypeckResults};
use rustc_span::Span;
use std::collections::{BTreeSet, HashMap};

fn plain(file: &File, span: Span) -> Option<Site> {
    let s = file.written(span).ok()?;
    // Also exclude an invocation that preserved every span, or a
    // cfg-disabled statement absent from both HIR and MIR.
    (!tokenize(file.snippet(s), FrontmatterAllowed::No).any(|t| {
        matches!(
            t.kind,
            K::Bang
                | K::Pound
                | K::BlockComment {
                    doc_style: Some(_),
                    ..
                }
                | K::LineComment { doc_style: Some(_) }
        )
    }))
    .then_some(s)
}

fn name(file: &File, ident: rustc_span::Ident) -> Option<Name> {
    let token = file.written(ident.span).ok()?;
    Some(Name {
        token,
        symbol: ident.name.to_string(),
        spelling: file.snippet(token).into(),
    })
}

fn string(tcx: TyCtxt<'_>, t: Ty<'_>) -> bool {
    matches!(*t.kind(), ty::Adt(def,args) if args.is_empty() && Some(def.did()) == tcx.lang_items().string())
}

fn product<'tcx>(tcx: TyCtxt<'tcx>, file: &File, def: LocalDefId, t: Ty<'tcx>) -> Option<Product> {
    let ty::Adt(adt, args) = *t.kind() else {
        return None;
    };
    let id = adt.did().as_local()?;
    if !args.is_empty()
        || tcx.local_parent(id) != tcx.local_parent(def)
        || !adt.is_struct()
        || adt.has_dtor(tcx)
        || adt.async_destructor(tcx).is_some()
        || tcx.expn_that_defined(adt.did()) != rustc_span::ExpnId::root()
    {
        return None;
    }
    let item = tcx.hir_expect_item(id);
    let hir::ItemKind::Struct(ident, g, hir::VariantData::Struct { fields, .. }) = item.kind else {
        return None;
    };
    if fields.len() != 2
        || !g.params.is_empty()
        || !g.predicates.is_empty()
        || !tcx.hir_attrs(item.hir_id()).is_empty()
    {
        return None;
    }
    plain(file, item.span)?;
    let env = ty::TypingEnv::non_body_analysis(tcx, def);
    let mut members = vec![];
    for (decl, field) in fields.iter().zip(&adt.non_enum_variant().fields) {
        let ty = field.ty(tcx, args);
        if decl.def_id.to_def_id() != field.did
            || decl.default.is_some()
            || !string(tcx, ty)
            || tcx.type_is_copy_modulo_regions(env, ty)
            || !ty.needs_drop(tcx, env)
        {
            return None;
        }
        members.push(name(file, decl.ident)?);
    }
    Some(Product {
        definition: id.local_def_index.as_u32(),
        title: title(tcx, id.to_def_id()),
        name: name(file, ident)?,
        fields: members,
    })
}

struct Reader<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    file: &'a File,
    ty: &'tcx TypeckResults<'tcx>,
    product: Product,
    ids: HashMap<hir::HirId, Slot>,
    used: BTreeSet<String>,
    bindings: Vec<Binding>,
}

impl<'tcx> Reader<'_, 'tcx> {
    fn bind(&mut self, pat: &hir::Pat<'tcx>, expected: Type) -> Option<()> {
        let P::Binding(mode @ hir::BindingMode(hir::ByRef::No, m), id, ident, None) = pat.kind
        else {
            return None;
        };
        if self.ty.pat_binding_modes().get(pat.hir_id) != Some(&mode)
            || self.ty.pat_adjustments().get(pat.hir_id).is_some()
            || (m.is_mut() && !self.bindings.is_empty())
        {
            return None;
        }
        let ty = self.ty.pat_ty(pat);
        let valid = match expected {
            Type::Product(d) => {
                matches!(*ty.kind(),ty::Adt(a,_) if a.did().index.as_u32()==d && a.did().is_local())
            }
            Type::String => string(self.tcx, ty),
            Type::Shared => {
                matches!(*ty.kind(),ty::Ref(_,t,hir::Mutability::Not) if string(self.tcx,t))
            }
        };
        let name = name(self.file, ident)?;
        if !valid
            || !self.used.insert(name.symbol.clone())
            || self.ids.insert(id, self.bindings.len()).is_some()
        {
            return None;
        }
        self.bindings.push(Binding {
            name,
            ty: expected,
            mutable: m.is_mut(),
        });
        Some(())
    }

    fn expr(&self, e: &hir::Expr<'tcx>) -> Option<Site> {
        if !self.ty.expr_adjustments(e).is_empty() {
            return None;
        }
        self.file.written(e.span).ok()
    }

    fn base(&self, e: &hir::Expr<'tcx>) -> Option<(Slot, Site)> {
        self.expr(e)?;
        let E::Path(hir::QPath::Resolved(None, path)) = e.kind else {
            return None;
        };
        let Res::Local(id) = path.res else {
            return None;
        };
        let [s] = path.segments else { return None };
        let slot = *self.ids.get(&id)?;
        let token = self.file.written(s.ident.span).ok()?;
        Some((slot, token))
    }

    fn selector(&self, id: hir::HirId, ident: rustc_span::Ident) -> Option<(Place, Site)> {
        let index = self.ty.opt_field_index(id)?.index();
        if self.product.fields.get(index)?.symbol != ident.name.as_str() {
            return None;
        }
        Some((Place::Field(index), self.file.written(ident.span).ok()?))
    }

    fn statement(&mut self, s: &hir::Stmt<'tcx>) -> Option<Let> {
        let hir::StmtKind::Let(local) = s.kind else {
            return None;
        };
        if local.ty.is_some()
            || local.els.is_some()
            || local.super_.is_some()
            || !matches!(local.source, hir::LocalSource::Normal)
            || self.ty.pat_adjustments().get(local.pat.hir_id).is_some()
        {
            return None;
        }
        let statement = self.file.written(s.span).ok()?;
        let init = local.init?;
        let inspection = self.expr(init)?.last;
        let (pat, mode, from, base, selector, pattern, row) = match local.pat.kind {
            P::Struct(_, [f], Some(_)) if f.is_shorthand => {
                let (0, base) = self.base(init)? else {
                    return None;
                };
                let (from, field) = self.selector(f.hir_id, f.ident)?;
                (f.pat, Mode::Move, from, base, Some(field), true, base.last)
            }
            P::Binding(..) => {
                let (mode, field) = match init.kind {
                    E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, e) => (Mode::Borrow, e),
                    E::Field(..) => (Mode::Move, init),
                    E::Path(..) => (Mode::Copy, init),
                    _ => return None,
                };
                let (from, base, selector, row) = if let E::Field(e, ident) = field.kind {
                    self.expr(field)?;
                    let (0, base) = self.base(e)? else {
                        return None;
                    };
                    let (from, token) = self.selector(field.hir_id, ident)?;
                    (from, base, Some(token), token.last)
                } else if mode == Mode::Copy {
                    let (slot, base) = self.base(init)?;
                    if self.bindings[slot].ty != Type::Shared {
                        return None;
                    }
                    (Place::Root(slot), base, None, base.last)
                } else {
                    return None;
                };
                (local.pat, mode, from, base, selector, false, row)
            }
            _ => return None,
        };
        self.bind(
            pat,
            match mode {
                Mode::Move => Type::String,
                _ => Type::Shared,
            },
        )?;
        Some(Let {
            statement,
            mode,
            from,
            base,
            selector,
            pattern,
            row,
            inspection,
        })
    }
}

pub(super) fn read(tcx: TyCtxt<'_>, file: &File, def: LocalDefId) -> Option<Function> {
    let hir::Node::Item(item) = tcx.hir_node_by_def_id(def) else {
        return None;
    };
    let hir::ItemKind::Fn {
        sig,
        generics,
        has_body: true,
        ..
    } = item.kind
    else {
        return None;
    };
    let head = sig.header;
    if !head.is_safe()
        || head.is_const()
        || head.is_async()
        || head.abi != rustc_abi::ExternAbi::Rust
        || !generics.params.is_empty()
        || !generics.predicates.is_empty()
        || sig.decl.c_variadic()
        || !matches!(sig.decl.output, hir::FnRetTy::DefaultReturn(_))
        || sig.decl.opt_delegation_sig_id().is_some()
        || tcx.expn_that_defined(def.to_def_id()) != rustc_span::ExpnId::root()
    {
        return None;
    }
    let body = tcx.hir_body_owned_by(def);
    let [param] = body.params else { return None };
    let E::Block(b, None) = body.value.kind else {
        return None;
    };
    if b.expr.is_some() || !matches!(b.rules, hir::BlockCheckMode::DefaultBlock) {
        return None;
    }
    let ty = tcx.typeck(def);
    let product = product(tcx, file, def, ty.pat_ty(param.pat))?;
    plain(file, item.span)?;
    let block = file.written(b.span).ok()?;
    let mut r = Reader {
        tcx,
        file,
        ty,
        product,
        ids: HashMap::new(),
        used: BTreeSet::new(),
        bindings: vec![],
    };
    r.bind(param.pat, Type::Product(r.product.definition))?;
    let statements = b
        .stmts
        .iter()
        .map(|s| r.statement(s))
        .collect::<Option<Vec<_>>>()?;

    // Subtract the interior newlines of block comments. Empty runs
    // (including a one-line body) owe no insertion stroke.
    let mut inside = BTreeSet::new();
    let mut row = block.first;
    let mut text = file.snippet(block);
    for token in tokenize(text, FrontmatterAllowed::No) {
        let (word, rest) = text.split_at(token.len as usize);
        let end = row + word.matches('\n').count();
        if matches!(token.kind, K::BlockComment { .. }) {
            inside.extend(row + 1..=end);
        }
        row = end;
        text = rest;
    }
    let mut breaks = vec![];
    let mut first = block.first + 1;
    for (after, last) in statements
        .iter()
        .map(|s| s.statement.first)
        .chain([block.last])
        .enumerate()
    {
        if first <= last {
            for &cut in inside.range(first..=last) {
                if first < cut {
                    breaks.push(Break {
                        first,
                        last: cut - 1,
                        before_brace: None,
                        after,
                    });
                }
                first = cut + 1;
            }
            if first <= last {
                breaks.push(Break {
                    first,
                    last,
                    after,
                    before_brace: None,
                });
            }
        }
        if let Some(s) = statements.get(after) {
            first = s.statement.last + 1;
        }
    }
    if statements.is_empty() && breaks.is_empty() {
        breaks.push(Break {
            first: block.last,
            last: block.last,
            after: 0,
            before_brace: Some(block.end - 1),
        });
    }
    Some(Function {
        product: r.product,
        block,
        bindings: r.bindings,
        statements,
        breaks,
    })
}
