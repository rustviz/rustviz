//! Eliminate everything except the written language of moves.
//! This walk reads neither the MIR nor the other decision.
use super::{Check, File, Kind, LocalDefId, Reason::*, Site, Span, TyCtxt};
use rustc_hir::{
    self as hir,
    def::{DefKind, Res},
    ExprKind as E, PatKind as P, StmtKind as S,
};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_middle::ty::{self, Ty};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(super) type Slot = usize;

#[derive(Serialize)]
pub(super) struct Function {
    pub block: Site,
    /// Row boundaries inside a token are not places for statements.
    #[serde(skip)]
    pub in_comment: BTreeSet<usize>,
    pub result: Kind,
    pub parameters: usize,
    pub bindings: Vec<Binding>,
    pub statements: Vec<Statement>,
    pub tail: Option<Expr>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<Site>,
    pub busiest: Option<(usize, usize)>,
}

#[derive(Serialize)]
pub(super) struct Binding {
    pub name: String,
    #[serde(skip)]
    pub label: String,
    pub token: Site,
    pub ty: Kind,
    pub mutable: bool,
}

#[derive(Serialize)]
pub(super) struct Statement {
    pub site: Site,
    pub action: Action,
}

#[derive(Serialize)]
pub(super) enum Action {
    Let { slot: Slot, value: Option<Expr> },
    Evaluate(Expr),
}

#[derive(Serialize)]
pub(super) struct Expr {
    pub site: Site,
    pub ty: Kind,
    pub form: Form,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Place {
    pub slot: Slot,
    pub token: Site,
}

#[derive(Serialize)]
pub(super) enum Form {
    Literal(Site),
    Read(Place),
    Assign {
        target: Place,
        value: Box<Expr>,
    },
    Call {
        path: Site,
        definition: String,
        args: Vec<Expr>,
        // The only accepted input of type &str is an immediate
        // literal for the resolved standard constructor.
        text: Option<Site>,
    },
}

fn kind(tcx: TyCtxt<'_>, t: Ty<'_>, span: Span) -> Check<Kind> {
    match t.kind() {
        ty::Int(ty::IntTy::I8) => Ok(Kind::I8),
        ty::Int(ty::IntTy::I16) => Ok(Kind::I16),
        ty::Int(ty::IntTy::I32) => Ok(Kind::I32),
        ty::Int(ty::IntTy::I64) => Ok(Kind::I64),
        ty::Int(ty::IntTy::I128) => Ok(Kind::I128),
        ty::Int(ty::IntTy::Isize) => Ok(Kind::Isize),
        ty::Uint(ty::UintTy::U8) => Ok(Kind::U8),
        ty::Uint(ty::UintTy::U16) => Ok(Kind::U16),
        ty::Uint(ty::UintTy::U32) => Ok(Kind::U32),
        ty::Uint(ty::UintTy::U64) => Ok(Kind::U64),
        ty::Uint(ty::UintTy::U128) => Ok(Kind::U128),
        ty::Uint(ty::UintTy::Usize) => Ok(Kind::Usize),
        ty::Float(ty::FloatTy::F32) => Ok(Kind::F32),
        ty::Float(ty::FloatTy::F64) => Ok(Kind::F64),
        ty::Char => Ok(Kind::Char),
        ty::Bool => Ok(Kind::Bool),
        ty::Tuple(fields) if fields.is_empty() => Ok(Kind::Unit),
        ty::Adt(a, _) if tcx.is_lang_item(a.did(), hir::LangItem::String) => Ok(Kind::String),
        _ => Err((Type, span)),
    }
}

fn source(tcx: TyCtxt<'_>, id: hir::HirId, span: Span) -> Check<()> {
    use hir::attrs::AttributeKind::*;
    if span.from_expansion() {
        return Err((Expansion, span));
    }
    for a in tcx.hir_attrs(id) {
        if matches!(
            a,
            hir::Attribute::Parsed(
                CustomMir(..)
                    | Naked(..)
                    | Coroutine(..)
                    | RustcIntrinsic
                    | TrackCaller(..)
                    | RustcNounwind
                    | Coverage(..)
                    | LoopMatch(..)
                    | ConstContinue(..)
            )
        ) {
            return Err((Attribute, span));
        }
    }
    Ok(())
}

// An identity macro can forward every inner span unchanged and cfg
// can erase entire statements. Lex the original item in addition to
// walking the surviving nodes. Never search raw comments or strings.
fn syntax(tcx: TyCtxt<'_>, span: Span) -> Check<()> {
    let text = tcx
        .sess
        .source_map()
        .span_to_snippet(span)
        .map_err(|_| (MissingSource, span))?;
    let mut start = span.lo();
    for token in tokenize(&text, FrontmatterAllowed::No) {
        let end = start + rustc_span::BytePos(token.len);
        let reason = match token.kind {
            K::Bang => Some(Expansion),
            K::Pound
            | K::LineComment { doc_style: Some(_) }
            | K::BlockComment {
                doc_style: Some(_), ..
            } => Some(Attribute),
            _ => None,
        };
        if let Some(reason) = reason {
            return Err((reason, span.with_lo(start).with_hi(end)));
        }
        start = end;
    }
    Ok(())
}

// A caller needs the callee's interface, even when its body uses
// operations outside this lesson. Do not recursively check callees.
fn signature(tcx: TyCtxt<'_>, d: LocalDefId, root: bool) -> Check<Kind> {
    let span = tcx.def_span(d);
    let hir::Node::Item(item) = tcx.hir_node_by_def_id(d) else {
        return Err((FunctionItem, span));
    };
    let hir::ItemKind::Fn {
        sig,
        generics,
        has_body: true,
        ..
    } = item.kind
    else {
        return Err((FunctionItem, span));
    };
    source(tcx, item.hir_id(), span)?;
    if root {
        syntax(tcx, item.span)?;
    }
    if sig.decl.opt_delegation_sig_id().is_some()
        || !sig.header.is_safe()
        || sig.header.is_const()
        || sig.header.is_async()
        || sig.header.abi != rustc_abi::ExternAbi::Rust
        || sig.decl.c_variadic()
    {
        return Err((Header, sig.span));
    }
    if !generics.params.is_empty() || !generics.predicates.is_empty() {
        return Err((Generic, sig.span));
    }
    let signature = tcx
        .fn_sig(d)
        .instantiate_identity()
        .skip_norm_wip()
        .skip_binder();
    for &t in signature.inputs() {
        kind(tcx, t, sig.span)?;
    }
    kind(tcx, signature.output(), sig.decl.output.span())
}

struct Reader<'a, 'tcx> {
    cx: TyCtxt<'tcx>,
    types: &'tcx ty::TypeckResults<'tcx>,
    file: &'a File,
    names: BTreeSet<String>,
    locals: HashMap<hir::HirId, Slot>,
    bindings: Vec<Binding>,
    transfers: BTreeMap<usize, usize>,
}

impl<'tcx> Reader<'_, 'tcx> {
    fn charge(&mut self, site: Site) {
        *self.transfers.entry(site.first).or_default() += 1;
    }

    fn bind(&mut self, p: &hir::Pat<'tcx>) -> Check<Slot> {
        source(self.cx, p.hir_id, p.span)?;
        let P::Binding(hir::BindingMode(hir::ByRef::No, mode), id, ident, None) = p.kind else {
            return Err((Pattern, p.span));
        };
        let slot = self.bindings.len();
        let name = ident.name.to_string();
        if !self.names.insert(name.clone()) || self.locals.insert(id, slot).is_some() {
            return Err((Name, p.span));
        }
        self.bindings.push(Binding {
            name,
            label: ident.to_string(),
            token: self.file.written(ident.span)?,
            ty: kind(self.cx, self.types.pat_ty(p), p.span)?,
            mutable: mode == hir::Mutability::Mut,
        });
        Ok(slot)
    }

    fn plain(&self, e: &hir::Expr<'tcx>) -> Check<Site> {
        source(self.cx, e.hir_id, e.span)?;
        if !self.types.expr_adjustments(e).is_empty() {
            return Err((Adjustment, e.span));
        }
        self.file.written(e.span)
    }

    fn place(&self, e: &hir::Expr<'tcx>) -> Check<Place> {
        self.plain(e)?;
        let E::Path(hir::QPath::Resolved(_, path)) = e.kind else {
            return Err((Projection, e.span));
        };
        let Res::Local(id) = path.res else {
            return Err((Projection, e.span));
        };
        let slot = *self.locals.get(&id).ok_or((Projection, e.span))?;
        let token = path
            .segments
            .last()
            .ok_or((MissingSource, e.span))?
            .ident
            .span;
        Ok(Place {
            slot,
            token: self.file.written(token)?,
        })
    }

    // Grouping changes an expression span without changing the
    // spelling of the path or the leading sign of a negative literal.
    fn start(&self, span: Span) -> Check<Span> {
        let s = self.file.written(span)?;
        let mut at = span.lo();
        for t in tokenize(self.file.snippet(s), FrontmatterAllowed::No) {
            let end = at + rustc_span::BytePos(t.len);
            if !matches!(
                t.kind,
                K::OpenParen | K::Whitespace | K::BlockComment { .. } | K::LineComment { .. }
            ) {
                return Ok(span.with_lo(at).with_hi(end));
            }
            at = end;
        }
        Err((MissingSource, span))
    }

    fn call(&mut self, f: &hir::Expr<'tcx>, args: &[hir::Expr<'tcx>], ty: Kind) -> Check<Form> {
        self.plain(f)?;
        let E::Path(ref q) = f.kind else {
            return Err((Call, f.span));
        };
        let Res::Def(role, id) = self.types.qpath_res(q, f.hir_id) else {
            return Err((Call, f.span));
        };
        let segment = match q {
            hir::QPath::Resolved(_, path) => path.segments.last().ok_or((MissingSource, f.span))?,
            hir::QPath::TypeRelative(_, segment) => *segment,
        };
        let end = segment.args().span_ext().unwrap_or(segment.ident.span);
        let path = self.file.written(self.start(f.span)?.to(end))?;
        // Even a constructor with a simple result type can contain
        // a const block in the path, with other definitions and names
        // of its own. That is not one callable name for this lesson.
        if tokenize(self.file.snippet(path), FrontmatterAllowed::No).any(|t| t.kind == K::OpenBrace)
        {
            return Err((Block, f.span));
        }
        self.charge(path);
        let definition = self.cx.def_path_str(id);
        let (args, text) = match role {
            DefKind::Fn => {
                let local = id.as_local().ok_or((Call, f.span))?;
                signature(self.cx, local, false).map_err(|_| (Call, f.span))?;
                let values = args
                    .iter()
                    .map(|arg| self.expr(arg))
                    .collect::<Check<Vec<_>>>()?;
                (values, None)
            }
            DefKind::AssocFn => {
                let [arg] = args else {
                    return Err((Call, f.span));
                };
                self.plain(arg)?;
                let E::Lit(lit) = arg.kind else {
                    return Err((Call, arg.span));
                };
                if ty != Kind::String
                    || !self
                        .cx
                        .is_diagnostic_item(rustc_span::Symbol::intern("from_fn"), id)
                    || !matches!(lit.node, rustc_ast::LitKind::Str(..))
                    || !matches!(self.types.expr_ty(arg).kind(),ty::Ref(_,inner,m) if !m.is_mut() && inner.is_str())
                {
                    return Err((Call, f.span));
                }
                (vec![], Some(self.file.written(lit.span)?))
            }
            _ => return Err((Call, f.span)),
        };
        Ok(Form::Call {
            path,
            definition,
            args,
            text,
        })
    }

    fn expr(&mut self, e: &hir::Expr<'tcx>) -> Check<Expr> {
        let site = self.plain(e)?;
        let ty = kind(self.cx, self.types.expr_ty(e), e.span)?;
        let form = match e.kind {
            E::Path(_) => {
                let place = self.place(e)?;
                self.charge(place.token);
                Form::Read(place)
            }
            E::Lit(lit) => Form::Literal(self.file.written(lit.span)?),
            E::Tup([]) => Form::Literal(site),
            E::Unary(hir::UnOp::Neg, arg) if matches!(arg.kind, E::Lit(_)) => {
                self.plain(arg)?;
                // The leading minus dates the value. Include its
                // operand in the link, even when it starts later.
                Form::Literal(self.file.written(self.start(e.span)?.to(arg.span))?)
            }
            E::Assign(left, right, _) => Form::Assign {
                value: Box::new(self.expr(right)?),
                target: self.place(left)?,
            },
            E::Call(f, args) => self.call(f, args, ty)?,
            E::Block(..) => return Err((Block, e.span)),
            E::If(..)
            | E::Match(..)
            | E::Loop(..)
            | E::Break(..)
            | E::Continue(..)
            | E::Ret(..) => return Err((Branch, e.span)),
            _ => return Err((Expression, e.span)),
        };
        Ok(Expr { site, ty, form })
    }
}

pub(super) fn read(tcx: TyCtxt<'_>, file: &File, def: LocalDefId) -> Check<Function> {
    let result = signature(tcx, def, true)?;
    let body = tcx.hir_body_owned_by(def);
    let mut r = Reader {
        cx: tcx,
        types: tcx.typeck(def),
        file,
        names: BTreeSet::new(),
        locals: HashMap::new(),
        bindings: Vec::new(),
        transfers: BTreeMap::new(),
    };
    for param in body.params {
        let slot = r.bind(param.pat)?;
        r.charge(r.bindings[slot].token);
    }
    let e = body.value;
    source(tcx, e.hir_id, e.span)?;
    let E::Block(block, None) = e.kind else {
        return Err((Block, e.span));
    };
    if block.targeted_by_break || !matches!(block.rules, hir::BlockCheckMode::DefaultBlock) {
        return Err((Block, block.span));
    }
    let mut statements = Vec::new();
    let mut terminal = None;
    let mut tail = block.expr;
    for (i, stmt) in block.stmts.iter().enumerate() {
        source(tcx, stmt.hir_id, stmt.span)?;
        let action = match stmt.kind {
            S::Let(l)
                if l.els.is_none()
                    && l.super_.is_none()
                    && matches!(l.source, hir::LocalSource::Normal) =>
            {
                // A declaration enters scope after its initializer.
                let value = l.init.map(|e| r.expr(e)).transpose()?;
                Action::Let {
                    slot: r.bind(l.pat)?,
                    value,
                }
            }
            S::Semi(
                e @ hir::Expr {
                    kind: E::Ret(Some(operand)),
                    ..
                },
            ) if i + 1 == block.stmts.len() && tail.is_none() => {
                // The never-typed control node has no value. Preserve
                // its own boundary and check the actual operand below.
                source(tcx, e.hir_id, e.span)?;
                terminal = Some(file.written(stmt.span)?);
                tail = Some(*operand);
                break;
            }
            S::Semi(e) | S::Expr(e) => Action::Evaluate(r.expr(e)?),
            _ => return Err((UnsupportedStatement, stmt.span)),
        };
        statements.push(Statement {
            site: file.written(stmt.span)?,
            action,
        });
    }
    use ty::adjustment::{Adjust, Adjustment as Coercion};
    // The function body ending in a return diverges. This adjustment
    // applies only to the block, never to the value being returned.
    match r.types.expr_adjustments(e) {
        [] => {}
        [Coercion {
            kind: Adjust::NeverToAny,
            target,
        }] if terminal.is_some()
            && r.types.expr_ty(e).is_never()
            && kind(tcx, *target, e.span)? == result => {}
        _ => return Err((Adjustment, e.span)),
    }
    let tail = tail.map(|e| r.expr(e)).transpose()?;
    if tail.as_ref().is_some_and(|e| e.ty != result) {
        return Err((Type, block.span));
    }
    let busiest = r
        .transfers
        .into_iter()
        .max_by_key(|&(line, n)| (n, std::cmp::Reverse(line)));
    let block = file.written(block.span)?;
    let text = file.snippet(block);
    let mut in_comment = BTreeSet::new();
    let mut row = block.first;
    let mut offset = 0;
    for token in tokenize(text, FrontmatterAllowed::No) {
        let end = offset + token.len as usize;
        let last = row + text[offset..end].matches('\n').count();
        if matches!(token.kind, K::BlockComment { .. }) {
            in_comment.extend(row + 1..=last);
        }
        row = last;
        offset = end;
    }
    Ok(Function {
        block,
        in_comment,
        result,
        parameters: body.params.len(),
        bindings: r.bindings,
        statements,
        tail,
        terminal,
        busiest,
    })
}
