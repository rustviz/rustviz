//! Reconstruct source extents from the compiler file. Recover the
//! parameter's fields by walking the resolved signature. Read the RHS
//! tokens against resolution and check which roles share one token.
use super::*;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_span::{FileName, Span};

pub(super) struct Listing<'a> {
    start: u32,
    text: &'a str,
    rows: Vec<usize>,
    pub directives: BTreeMap<usize, bool>,
}

impl<'a> Listing<'a> {
    pub fn load(tcx: TyCtxt<'_>, file: &'a File) -> Result<Self> {
        let map = tcx.sess.source_map();
        let selected = if let Some(path) = &file.path {
            map.files()
                .iter()
                .find(
                    |f| matches!(&f.name,FileName::Real(r) if r.local_path()==Some(path.as_path())),
                )
                .cloned()
                .context("selected rustc file")?
        } else {
            map.lookup_source_file(tcx.def_span(hir::def_id::CRATE_DEF_ID).lo())
        };
        let text = selected.src.as_deref().context("missing source")?.as_str();
        let mut rows = vec![0];
        rows.extend(
            text.bytes()
                .enumerate()
                .filter(|&(_, c)| c == b'\n')
                .map(|(i, _)| i + 1),
        );
        ensure!(text == file.text && rows == file.lines, "different listing");
        let mut at = rustc_lexer::strip_shebang(text).unwrap_or(0);
        let mut directives = BTreeMap::new();
        for t in tokenize(&text[at..], FrontmatterAllowed::Yes) {
            let end = at + t.len as usize;
            if let K::LineComment { doc_style: None } = t.kind {
                let directive = text[at + 2..end]
                    .trim_start()
                    .strip_prefix("rustviz")
                    .and_then(|v| v.trim_start().strip_prefix(':'))
                    .and_then(|s| s.split_whitespace().next());
                if let Some(word @ ("skip" | "hide")) = directive {
                    directives.insert(rows.partition_point(|&start| start <= at), word == "hide");
                }
            }
            at = end;
        }
        Ok(Self {
            start: selected.start_pos.0,
            text: &file.text,
            rows,
            directives,
        })
    }

    fn site(&self, start: usize, end: usize) -> Option<Site> {
        self.text.get(start..end)?;
        let line = |at| self.rows.partition_point(|&lo| lo <= at);
        Some(Site {
            first: line(start),
            last: line(end.saturating_sub(1).max(start)),
            start,
            end,
        })
    }

    pub fn at(&self, s: Span) -> Option<Site> {
        if s.is_dummy() {
            return None;
        }
        self.site(
            s.lo().0.checked_sub(self.start)? as usize,
            s.hi().0.checked_sub(self.start)? as usize,
        )
    }

    fn spelling(&self, s: Site) -> &str {
        &self.text[s.start..s.end]
    }

    fn name(&self, id: rustc_span::Ident) -> Option<Name> {
        let token = self.at(id.span)?;
        Some(Name {
            symbol: id.name.to_string(),
            spelling: self.spelling(token).to_owned(),
            token,
        })
    }

    fn plain(&self, span: Span) -> Option<()> {
        let site = self.at(span)?;
        for t in tokenize(self.spelling(site), FrontmatterAllowed::No) {
            match t.kind {
                K::Pound
                | K::Bang
                | K::LineComment { doc_style: Some(_) }
                | K::BlockComment {
                    doc_style: Some(_), ..
                } => return None,
                _ => {}
            }
        }
        (!span.from_expansion()).then_some(())
    }

    // The binding must be a single by-value name, including after
    // typeck has applied the edition's match ergonomics.
    fn binding<'tcx>(
        &self,
        ty: &ty::TypeckResults<'tcx>,
        pat: &hir::Pat<'tcx>,
        kind: Type,
    ) -> Option<(hir::HirId, Binding)> {
        let hir::PatKind::Binding(mode, id, ident, None) = pat.kind else {
            return None;
        };
        let hir::BindingMode(hir::ByRef::No, m) = *ty.pat_binding_modes().get(pat.hir_id)? else {
            return None;
        };
        if mode != hir::BindingMode(hir::ByRef::No, m)
            || ty.pat_adjustments().get(pat.hir_id).is_some()
        {
            return None;
        }
        Some((
            id,
            Binding {
                name: self.name(ident)?,
                ty: kind,
                mutable: m.is_mut(),
            },
        ))
    }

    fn breaks(&self, block: Site, stmts: &[Let]) -> Option<Vec<Break>> {
        let mut gaps: Vec<Break> = vec![];
        // Enumerate each line start outside a token, then classify
        // by byte inclusion rather than by a statement's row count.
        let mut forbidden = BTreeSet::new();
        let mut start = block.start;
        for t in tokenize(self.spelling(block), FrontmatterAllowed::No) {
            let end = start + t.len as usize;
            if t.kind != K::Whitespace {
                forbidden.extend(
                    self.text[start..end]
                        .match_indices('\n')
                        .map(|(i, _)| start + i + 1),
                );
            }
            start = end;
        }
        for row in block.first + 1..=block.last {
            let at = self.rows[row - 1];
            let after = stmts.partition_point(|s| s.statement.end <= at);
            if forbidden.contains(&at) || stmts.get(after).is_some_and(|s| s.statement.start < at) {
                continue;
            }
            if let Some(g) = gaps
                .last_mut()
                .filter(|g| g.after == after && g.last + 1 == row)
            {
                g.last = row;
            } else {
                gaps.push(Break {
                    first: row,
                    last: row,
                    before_brace: None,
                    after,
                });
            }
        }
        if gaps.is_empty() && stmts.is_empty() {
            let end = block.end.checked_sub(1)?;
            if self.text.as_bytes().get(end) != Some(&b'}') {
                return None;
            }
            let at = self.site(end, block.end)?;
            gaps.push(Break {
                first: at.first,
                last: at.last,
                after: 0,
                before_brace: Some(end),
            });
        }
        Some(gaps)
    }

    pub fn function(&self, tcx: TyCtxt<'_>, def: LocalDefId) -> Option<Function> {
        if tcx.def_kind(def) != DefKind::Fn
            || tcx.expn_that_defined(def.to_def_id()) != rustc_span::ExpnId::root()
        {
            return None;
        }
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
        if sig.decl.inputs.len() != 1
            || !matches!(sig.decl.output, hir::FnRetTy::DefaultReturn(_))
            || !generics.params.is_empty()
            || !generics.predicates.is_empty()
            || sig.header.is_const()
            || sig.header.is_async()
            || !sig.header.is_safe()
            || sig.header.abi != rustc_abi::ExternAbi::Rust
            || sig.decl.c_variadic()
            || sig.decl.opt_delegation_sig_id().is_some()
        {
            return None;
        }
        let signature = tcx
            .fn_sig(def)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
        let [base] = signature.inputs() else {
            return None;
        };
        let ty::Adt(adt, args) = *base.kind() else {
            return None;
        };
        let parent = adt.did().as_local()?;
        if !args.is_empty()
            || tcx.parent(adt.did()) != tcx.parent(def.to_def_id())
            || !adt.is_struct()
            || adt.destructor(tcx).is_some()
            || adt.async_destructor(tcx).is_some()
            || tcx.expn_that_defined(adt.did()) != rustc_span::ExpnId::root()
        {
            return None;
        }
        let defn = tcx.hir_expect_item(parent);
        let hir::ItemKind::Struct(_, g, hir::VariantData::Struct { fields: syntax, .. }) =
            defn.kind
        else {
            return None;
        };
        let fields = &adt.non_enum_variant().fields;
        if fields.len() != 2
            || !g.params.is_empty()
            || !g.predicates.is_empty()
            || !tcx.hir_attrs(defn.hir_id()).is_empty()
        {
            return None;
        }
        self.plain(item.span)?;
        self.plain(defn.span)?;
        let declared = |d| {
            self.name(rustc_span::Ident::new(
                tcx.item_name(d),
                tcx.def_ident_span(d)?,
            ))
        };
        let mut members = vec![];
        for (index, f) in fields.iter_enumerated() {
            let t = f.ty(tcx, args);
            if !tcx.is_lang_item(t.ty_adt_def()?.did(), hir::LangItem::String)
                || syntax[index.index()].default.is_some()
            {
                return None;
            }
            members.push(declared(f.did)?);
        }
        let mut title = tcx.def_path_str(adt.did());
        if ["Box", "Vec", "String", "Option"].contains(&title.as_str())
            || hir::PrimTy::from_name(tcx.item_name(adt.did())).is_some()
        {
            title.insert_str(0, "crate::");
        }
        let product = Product {
            title,
            definition: adt.did().index.as_u32(),
            name: declared(adt.did())?,
            fields: members,
        };
        let body = tcx.hir_body_owned_by(def);
        let hir::ExprKind::Block(b, None) = body.value.kind else {
            return None;
        };
        if b.expr.is_some() || !matches!(b.rules, hir::BlockCheckMode::DefaultBlock) {
            return None;
        }
        let block = self.at(b.span)?;
        let types = tcx.typeck(def);
        let (id, parameter) = self.binding(
            types,
            body.params.first()?.pat,
            Type::Product(product.definition),
        )?;
        let mut ids = vec![id];
        let mut names = BTreeSet::from([parameter.name.symbol.clone()]);
        let mut bindings = vec![parameter];
        let mut statements = vec![];
        for stmt in b.stmts {
            let hir::StmtKind::Let(s) = stmt.kind else {
                return None;
            };
            if s.ty.is_some()
                || s.els.is_some()
                || s.super_.is_some()
                || !matches!(s.source, hir::LocalSource::Normal)
                || types.pat_adjustments().get(s.pat.hir_id).is_some()
            {
                return None;
            }
            let init = s.init?;
            let statement = self.at(s.span)?;
            let mut selector = None;
            let mut e = init;
            let mut mode = Mode::Copy;
            let mut pattern = false;
            let mut pat = s.pat;
            if let hir::PatKind::Struct(_, [f], Some(_)) = s.pat.kind {
                if !f.is_shorthand {
                    return None;
                }
                selector = Some((f.ident, f.hir_id));
                mode = Mode::Move;
                pattern = true;
                pat = f.pat;
            } else {
                if let hir::ExprKind::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, inner) =
                    e.kind
                {
                    mode = Mode::Borrow;
                    e = inner;
                }
                if let hir::ExprKind::Field(obj, ident) = e.kind {
                    if !types.expr_adjustments(e).is_empty() {
                        return None;
                    }
                    selector = Some((ident, e.hir_id));
                    if mode != Mode::Borrow {
                        mode = Mode::Move;
                    }
                    e = obj;
                }
            }
            if !types.expr_adjustments(init).is_empty() || !types.expr_adjustments(e).is_empty() {
                return None;
            }
            let hir::ExprKind::Path(hir::QPath::Resolved(None, path)) = e.kind else {
                return None;
            };
            let hir::def::Res::Local(src) = path.res else {
                return None;
            };
            let slot = ids.iter().position(|&v| v == src)?;
            let [component] = path.segments else {
                return None;
            };
            let base = self.at(component.ident.span)?;
            let (from, selector, row) = if let Some((ident, id)) = selector {
                if slot != 0 {
                    return None;
                }
                let k = fields.iter().position(|f| f.name == ident.name)?;
                if types.opt_field_index(id)?.index() != k {
                    return None;
                }
                let at = self.at(ident.span)?;
                (
                    Place::Field(k),
                    Some(at),
                    if pattern { base.last } else { at.last },
                )
            } else {
                if mode != Mode::Copy || bindings[slot].ty != Type::Shared {
                    return None;
                }
                (Place::Root(slot), None, base.last)
            };
            let kind = if mode == Mode::Move {
                Type::String
            } else {
                Type::Shared
            };
            let (key, binding) = self.binding(types, pat, kind)?;
            if binding.mutable || !names.insert(binding.name.symbol.clone()) {
                return None;
            }
            ids.push(key);
            bindings.push(binding);
            statements.push(Let {
                statement,
                mode,
                from,
                base,
                selector,
                pattern,
                row,
                inspection: self.at(init.span)?.last,
            });
        }
        let breaks = self.breaks(block, &statements)?;
        Some(Function {
            block,
            product,
            bindings,
            statements,
            breaks,
        })
    }
}

impl Listing<'_> {
    pub fn debug_name(&self, span: Span) -> Option<Site> {
        let site = self.at(span)?;
        let mut pos = site.start;
        let mut ident = None;
        for t in tokenize(self.spelling(site), FrontmatterAllowed::No) {
            let end = pos + t.len as usize;
            if matches!(t.kind, K::Ident | K::RawIdent) && &self.text[pos..end] != "mut" {
                if ident.is_some() {
                    return None;
                }
                ident = self.site(pos, end);
            }
            pos = end;
        }
        ident
    }
}
