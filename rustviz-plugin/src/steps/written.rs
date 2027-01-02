//! Eliminate everything except the written language of moves.
//! This walk reads neither the MIR nor the other decision.
mod borrowing;
mod branches;
mod construction;
mod format;
mod items;
mod iteration;
mod vector;

use super::expansion::Invocation;
use rustc_hir::def_id::DefId;

use super::history::{Access, BorrowKind, Constant, Field, Shape};
use super::words::Ground;
use super::{history::Operator, Check, File, Kind, LocalDefId, Reason::*, Site, Span, TyCtxt};
use rustc_hir::{
    self as hir,
    def::{DefKind, Res},
    intravisit::Visitor,
    ExprKind as E, PatKind as P, StmtKind as S,
};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_middle::ty::{self, Ty};
use rustc_span::BytePos;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::ControlFlow;

pub(super) use super::answer::Slot;

#[derive(Serialize)]
pub(super) struct Function {
    #[serde(skip)]
    pub ways: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iteration: Option<super::loops::Syntax>,
    #[serde(flatten)]
    pub body: Scope,
    /// All tracked statement results, in order of their semicolons.
    /// A visit can skip any number of these statements.
    #[serde(skip)]
    pub discards: Vec<(Site, Kind)>,
    /// Row boundaries inside a token are not places for statements.
    #[serde(skip)]
    pub in_comment: BTreeSet<usize>,
    pub result: Kind,
    pub parameters: usize,
    pub bindings: Vec<Binding>,
    pub busiest: Option<(usize, usize)>,
}

#[derive(Serialize)]
pub(super) struct Scope {
    pub block: Site,
    pub statements: Vec<Statement>,
    pub tail: Option<Expr>,
    /// Reborrow the block's result after its lexical close.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outgoing: Option<Outgoing>,
    #[serde(flatten)]
    pub enclosure: Option<Enclosure>,
}

// A statement cut refers to the entire return or grouping. The
// delivered value still has the date and links of its own producer.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Enclosure {
    Terminal {
        #[serde(flatten)]
        statement: Site,
        #[serde(skip)]
        end: usize,
    },
    TailStatement(Site),
}

impl Scope {
    pub fn return_end(&self) -> Option<usize> {
        match self.enclosure {
            Some(Enclosure::Terminal { end, .. }) => Some(end),
            _ => None,
        }
    }

    pub fn tail_extent(&self) -> Option<Site> {
        match self.enclosure {
            Some(Enclosure::Terminal { statement: s, .. } | Enclosure::TailStatement(s)) => Some(s),
            None => None,
        }
    }

    pub fn result(&self) -> Option<&Expr> {
        let mut e = self.tail.as_ref()?;
        while let Form::Block(body) = &e.form {
            e = body.tail.as_ref()?;
        }
        Some(e)
    }
}

#[derive(Serialize)]
pub(super) struct Binding {
    pub name: String,
    #[serde(skip)]
    pub label: String,
    #[serde(skip)]
    pub spelling: String,
    #[serde(skip)]
    pub declared: Site,
    #[serde(skip)]
    pub scope: Site,
    pub token: Site,
    pub ty: Kind,
    pub mutable: bool,
}

#[derive(Serialize)]
pub(super) struct Statement {
    pub site: Site,
    /// Complete extent before the following break. An optional trailing
    /// semicolon can be on a later row than the closing brace.
    #[serde(skip)]
    pub complete: Site,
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
    /// The expression itself, without any surrounding grouping.
    #[serde(skip)]
    pub ungrouped: Site,
    pub ty: Kind,
    pub form: Form,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Place {
    pub slot: Slot,
    pub token: Site,
}

/// The name r always denotes its binding. Only the explicit
/// dereference writes through it to a separate place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Target {
    #[serde(flatten)]
    pub place: Place,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub through: bool,
}

impl Target {
    pub fn direct(place: Place) -> Self {
        Self {
            place,
            through: false,
        }
    }
}

#[derive(Serialize)]
pub(super) struct Ingredient {
    pub field: Field,
    pub value: Expr,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constant: Option<(Constant, usize)>,
}

#[derive(Serialize, Copy, Clone)]
pub(super) struct Forwarding {
    pub kind: BorrowKind,
    pub storage: Option<Site>,
}

/// A built-in adjustment on the completed arm, choice or block.
/// A shared base needs a transfer, but borrows no new place.
#[derive(Serialize, Copy, Clone)]
#[serde(untagged)]
pub(super) enum Outgoing {
    Reborrow(Forwarding),
    Shared,
}

#[derive(Serialize)]
pub(super) struct Alternative {
    pub label: super::history::Label,
    pub body: Option<Expr>,
}

#[derive(Serialize)]
pub(super) enum Form {
    Next {
        /// Evaluated only on the incoming edge to the first test.
        setup: Vec<Expr>,
    },
    Break,
    Continue,
    Mention {
        source: Place,
        pattern: Site,
        body: Option<Box<Expr>>,
    },
    Choose {
        /// The switch can test the inner operand of one or more
        /// written ! operators. Retain the complete condition too.
        #[serde(skip_serializing_if = "Option::is_none")]
        negated: Option<Site>,
        test: Box<Expr>,
        arms: Vec<Alternative>,
        #[serde(skip_serializing_if = "Option::is_none")]
        outgoing: Option<Outgoing>,
    },
    Build {
        shape: Shape,
        fields: Vec<Ingredient>,
    },
    Block(Box<Scope>),
    Calculate {
        op: Operator,
        args: Vec<Expr>,
    },
    Update {
        target: Target,
        op: Operator,
        value: Box<Expr>,
    },
    Literal(Site),
    Read(Place),
    Share(Place),
    Load(Place),
    Borrow {
        #[serde(flatten)]
        source: Place,
        #[serde(skip_serializing_if = "Access::direct_shared")]
        access: Access,
        #[serde(skip_serializing_if = "Option::is_none")]
        forward: Option<Forwarding>,
    },
    Assign {
        target: Target,
        value: Box<Expr>,
    },
    Format {
        path: Site,
        definition: String,
        args: Vec<Place>,
        format: super::formatting::Format,
    },
    Call {
        path: Site,
        definition: String,
        args: Vec<Expr>,
        // Only the standard String constructor receives an immediate
        // literal directly here. Other references are ordinary args.
        text: Option<Site>,
    },
}

fn kind<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    owner: LocalDefId,
    t: Ty<'tcx>,
    span: Span,
) -> Check<Kind> {
    match t.kind() {
        ty::Int(ty::IntTy::I8) => Ok(Kind::Value(Ground::I8)),
        ty::Int(ty::IntTy::I16) => Ok(Kind::Value(Ground::I16)),
        ty::Int(ty::IntTy::I32) => Ok(Kind::Value(Ground::I32)),
        ty::Int(ty::IntTy::I64) => Ok(Kind::Value(Ground::I64)),
        ty::Int(ty::IntTy::I128) => Ok(Kind::Value(Ground::I128)),
        ty::Int(ty::IntTy::Isize) => Ok(Kind::Value(Ground::Isize)),
        ty::Uint(ty::UintTy::U8) => Ok(Kind::Value(Ground::U8)),
        ty::Uint(ty::UintTy::U16) => Ok(Kind::Value(Ground::U16)),
        ty::Uint(ty::UintTy::U32) => Ok(Kind::Value(Ground::U32)),
        ty::Uint(ty::UintTy::U64) => Ok(Kind::Value(Ground::U64)),
        ty::Uint(ty::UintTy::U128) => Ok(Kind::Value(Ground::U128)),
        ty::Uint(ty::UintTy::Usize) => Ok(Kind::Value(Ground::Usize)),
        ty::Float(ty::FloatTy::F32) => Ok(Kind::Value(Ground::F32)),
        ty::Float(ty::FloatTy::F64) => Ok(Kind::Value(Ground::F64)),
        ty::Char => Ok(Kind::Value(Ground::Char)),
        ty::Bool => Ok(Kind::Value(Ground::Bool)),
        ty::Tuple(fields) if fields.is_empty() => Ok(Kind::UNIT),
        ty::Adt(a, args) if args.is_empty() && tcx.is_lang_item(a.did(), hir::LangItem::String) => {
            Ok(Kind::STRING)
        }
        ty::Tuple(_) | ty::Adt(..) => super::whole::classify(
            tcx,
            file,
            ty::TypingEnv::non_body_analysis(tcx, owner),
            t,
            span,
        ),
        ty::Ref(_, inner, m) => match inner.kind() {
            ty::Str if !m.is_mut() => Ok(Kind::STR),
            ty::Str | ty::Ref(..) => Err((Type, span)),
            _ => match kind(tcx, file, owner, *inner, span)? {
                Kind::Value(ground) if m.is_mut() => Ok(Kind::Mutable(ground)),
                Kind::Value(ground) => Ok(Kind::Shared(ground)),
                Kind::Shared(_) | Kind::Mutable(_) => Err((Type, span)),
            },
        },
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
fn syntax(tcx: TyCtxt<'_>, span: Span, bangs: &mut BTreeSet<BytePos>) -> Check<()> {
    let text = tcx
        .sess
        .source_map()
        .span_to_snippet(span)
        .map_err(|_| (MissingSource, span))?;
    let mut start = span.lo();
    for token in tokenize(&text, FrontmatterAllowed::No) {
        let end = start + rustc_span::BytePos(token.len);
        let reason = match token.kind {
            // Charge each bang except != to one resolved invocation
            // or a built-in Boolean negation at an if dispatch.
            K::Bang if text.as_bytes().get((end - span.lo()).0 as usize) != Some(&b'=') => {
                bangs.insert(start);
                None
            }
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

// Normalization can erase part of a type, including an entire
// anonymous body in an alias argument. Check the written declaration
// and the annotations and paths of this body before relying on types.
struct WrittenTypes<'tcx> {
    tcx: TyCtxt<'tcx>,
    // An underscore alone in angle brackets can stand for either
    // a type or a constant. Only the declaration can settle it.
    type_arguments: std::collections::HashSet<hir::HirId>,
}

impl<'tcx> WrittenTypes<'tcx> {
    fn new(tcx: TyCtxt<'tcx>) -> Self {
        Self {
            tcx,
            type_arguments: Default::default(),
        }
    }
}

impl<'hir> Visitor<'hir> for WrittenTypes<'_> {
    type Result = ControlFlow<Span>;

    // A binder such as for<'a> fn(i32) declares a lifetime
    // without ever using it. Normalization can erase the binder.
    fn visit_generic_param(&mut self, p: &'hir hir::GenericParam<'hir>) -> Self::Result {
        if matches!(
            p.kind,
            hir::GenericParamKind::Lifetime {
                kind: hir::LifetimeParamKind::Explicit
            }
        ) {
            return ControlFlow::Break(p.span);
        }
        hir::intravisit::walk_generic_param(self, p)
    }

    fn visit_lifetime(&mut self, lt: &'hir hir::Lifetime) -> Self::Result {
        if lt.syntax == hir::LifetimeSyntax::Implicit {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(lt.ident.span)
        }
    }

    fn visit_path_segment(&mut self, seg: &'hir hir::PathSegment<'hir>) -> Self::Result {
        use ty::GenericParamDefKind as Param;
        if let Some(args) = seg.args.filter(|a| {
            a.args
                .iter()
                .any(|a| matches!(a, hir::GenericArg::Infer(_)))
        }) {
            if let Res::Def(kind, mut def) = seg.res {
                if matches!(kind, DefKind::Ctor(..)) {
                    def = self.tcx.parent(def);
                }
                if self.tcx.def_kind(def) == DefKind::Variant {
                    def = self.tcx.parent(def);
                }
                if matches!(
                    self.tcx.def_kind(def),
                    DefKind::Struct
                        | DefKind::Union
                        | DefKind::Enum
                        | DefKind::TyAlias
                        | DefKind::AssocTy
                        | DefKind::Trait
                        | DefKind::TraitAlias
                        | DefKind::Fn
                        | DefKind::AssocFn
                ) {
                    let sig = self.tcx.generics_of(def);
                    let params = sig.own_params.iter().filter(|p| {
                        !matches!(p.kind, Param::Lifetime) && !(p.index == 0 && sig.has_self)
                    });
                    let explicit = args
                        .args
                        .iter()
                        .filter(|a| !matches!(a, hir::GenericArg::Lifetime(_)));
                    for (p, a) in params.zip(explicit) {
                        if let (Param::Type { .. }, hir::GenericArg::Infer(arg)) = (&p.kind, a) {
                            self.type_arguments.insert(arg.hir_id);
                        }
                    }
                }
            }
        }
        hir::intravisit::walk_path_segment(self, seg)
    }

    fn visit_infer(
        &mut self,
        id: hir::HirId,
        at: Span,
        kind: hir::intravisit::InferKind<'hir>,
    ) -> Self::Result {
        use hir::intravisit::InferKind;
        match kind {
            InferKind::Ty(_) => ControlFlow::Continue(()),
            InferKind::Ambig(_) if self.type_arguments.remove(&id) => ControlFlow::Continue(()),
            _ => ControlFlow::Break(at),
        }
    }

    fn visit_param_bound(&mut self, b: &'hir hir::GenericBound<'hir>) -> Self::Result {
        ControlFlow::Break(b.span())
    }

    fn visit_poly_trait_ref(&mut self, b: &'hir hir::PolyTraitRef<'hir>) -> Self::Result {
        ControlFlow::Break(b.span)
    }

    fn visit_const_arg(&mut self, c: &'hir hir::ConstArg<'hir, hir::AmbigArg>) -> Self::Result {
        ControlFlow::Break(c.span)
    }
}

// A caller needs the callee's interface, even when its body uses
// operations outside this lesson. Do not recursively check callees.
fn signature(
    tcx: TyCtxt<'_>,
    file: &File,
    d: LocalDefId,
    root: Option<&mut BTreeSet<BytePos>>,
) -> Check<Kind> {
    let span = tcx.def_span(d);
    let item = match tcx.hir_node_by_def_id(d) {
        hir::Node::Item(item) => item,
        // A callee's parent says nothing about the caller's.
        hir::Node::ImplItem(_) if root.is_some() => return Err((ImplItem, span)),
        _ => return Err((FunctionItem, span)),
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
    let mut never_result = false;
    if let Some(bangs) = root {
        syntax(tcx, item.span, bangs)?;
        if let hir::FnRetTy::Return(t) = sig.decl.output {
            if matches!(t.kind, hir::TyKind::Never) {
                source(tcx, t.hir_id, t.span)?;
                never_result = bangs.remove(&t.span.lo());
            }
        }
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
    // Only the independent late-bound regions that rustc introduces
    // for elided input lifetimes may appear in a signature.
    if !generics.predicates.is_empty()
        || generics.params.iter().any(|p| {
            !matches!(
                p.kind,
                hir::GenericParamKind::Lifetime {
                    kind: hir::LifetimeParamKind::Elided(hir::MissingLifetimeKind::Ampersand)
                }
            )
        })
    {
        return Err((Generic, sig.span));
    }
    if let ControlFlow::Break(at) = WrittenTypes::new(tcx).visit_fn_decl(sig.decl) {
        return Err((Type, at));
    }
    let signature = tcx
        .fn_sig(d)
        .instantiate_identity()
        .skip_norm_wip()
        .skip_binder();
    let mut regions = BTreeSet::new();
    if signature.inputs().len() != sig.decl.inputs.len() {
        return Err((Header, sig.span));
    }
    for (&t, syntax) in signature.inputs().iter().zip(sig.decl.inputs) {
        if kind(tcx, file, d, t, sig.span)?.is_reference() {
            reference_type(syntax)?;
            let ty::Ref(r, _, _) = *t.kind() else {
                return Err((Type, syntax.span));
            };
            let ty::ReBound(ty::BoundVarIndexKind::Bound(ty::INNERMOST), bound) = r.kind() else {
                return Err((Generic, syntax.span));
            };
            if !regions.insert(bound.var) {
                return Err((Generic, syntax.span));
            }
        }
    }
    if regions.len() != generics.params.len() {
        return Err((Generic, sig.span));
    }
    let result = if never_result && signature.output().is_never() {
        Kind::NEVER
    } else {
        kind(tcx, file, d, signature.output(), sig.decl.output.span())?
    };
    if result.is_reference() {
        return Err((Type, sig.decl.output.span()));
    }
    Ok(result)
}

fn reference_type(t: &hir::Ty<'_>) -> Check<()> {
    match t.kind {
        hir::TyKind::Ref(..) | hir::TyKind::Infer(()) => Ok(()),
        _ => Err((Type, t.span)),
    }
}

// A local supplied to an operator is read without a mark. Keep
// such inputs through the scalar calls and operators that pass
// their result along. A store, return or discard finishes the chain.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    Finish,
    Argument,
    Arithmetic,
}

pub(super) fn standard_drop(tcx: TyCtxt<'_>, q: &hir::QPath<'_>, id: DefId) -> bool {
    !id.is_local()
        && tcx.is_diagnostic_item(rustc_span::sym::mem_drop, id)
        && matches!(q, hir::QPath::Resolved(_, p)
                    if p.segments.last().is_some_and(|s| s.ident.name == rustc_span::sym::drop))
}

struct Reader<'a, 'tcx> {
    positions: &'a super::roles::Positions,
    iteration: Option<super::loops::Syntax>,
    breaks: Vec<Site>,
    continues: Vec<Site>,
    bangs: BTreeSet<BytePos>,
    branching: bool,
    cx: TyCtxt<'tcx>,
    types: &'tcx ty::TypeckResults<'tcx>,
    file: &'a File,
    visible: HashMap<String, Vec<Slot>>,
    discards: Vec<(Site, Kind)>,
    locals: HashMap<hir::HirId, Slot>,
    bindings: Vec<Binding>,
    transfers: BTreeMap<usize, usize>,
    changes: Vec<usize>,
    // A later numerical read can be the first conflict on a
    // pointer. Reserve room for its mark even inside a calculation.
    exposed: BTreeSet<Slot>,
    pending: Vec<(Slot, usize, Span)>,
}

impl<'tcx> Reader<'_, 'tcx> {
    // A nested statement delivers only its own inputs. A read
    // waiting in an earlier operand survives that whole statement.
    fn finish(&mut self, base: usize) -> Check<()> {
        for (slot, version, span) in self.pending.drain(base..) {
            if self.changes[slot] != version {
                return Err((ChangedOperand, span));
            }
        }
        Ok(())
    }

    fn charge(&mut self, site: Site) {
        *self.transfers.entry(site.first).or_default() += 1;
    }

    fn bind(&mut self, p: &hir::Pat<'tcx>, declared: Span, scope: Site) -> Check<Slot> {
        source(self.cx, p.hir_id, p.span)?;
        let P::Binding(hir::BindingMode(hir::ByRef::No, mode), id, ident, None) = p.kind else {
            return Err((Pattern, p.span));
        };
        let slot = self.bindings.len();
        let name = ident.name.to_string();
        if self.locals.insert(id, slot).is_some() {
            return Err((Name, p.span));
        }
        self.changes.push(0);
        self.bindings.push(Binding {
            name,
            declared: self.file.written(declared)?,
            scope,
            label: ident.to_string(),
            spelling: ident.to_string(),
            token: self.file.written(ident.span)?,
            ty: kind(
                self.cx,
                self.file,
                self.types.hir_owner.def_id,
                self.types.pat_ty(p),
                p.span,
            )?,
            mutable: mode == hir::Mutability::Mut,
        });
        Ok(slot)
    }

    fn plain(&self, e: &hir::Expr<'tcx>) -> Check<Site> {
        source(self.cx, e.hir_id, e.span)?;
        use ty::adjustment::{Adjust, Adjustment as Step, AutoBorrow, AutoBorrowMutability};
        match self.types.expr_adjustments(e) {
            [] => {}
            // With a type annotation rustc can reborrow an existing &T.
            // This pair changes only the region. Never follow an
            // overloaded dereference or change the pointee type.
            [Step {
                kind: Adjust::Deref(ty::adjustment::DerefAdjustKind::Builtin),
                target: inner,
            }, Step {
                kind: Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not)),
                target,
            }] if [self.types.expr_ty(e), *target]
                .iter()
                .all(|t| matches!(t.kind(),ty::Ref(_,v,hir::Mutability::Not) if v==inner)) => {}
            _ => return Err((Adjustment, e.span)),
        }
        self.file.written(e.span)
    }

    fn place(&self, e: &hir::Expr<'tcx>) -> Check<Place> {
        self.plain(e)?;
        self.local(e)
    }

    // The caller checks the outer adjustments (a method receiver
    // can have an autoref). The written inner place has none.
    fn dereference(&self, e: &hir::Expr<'tcx>, mutable: bool) -> Check<Place> {
        let E::Unary(hir::UnOp::Deref, ptr) = e.kind else {
            return Err((Projection, e.span));
        };
        let base = self.place(ptr)?;
        let ty::Ref(_, inner, m) = *self.types.expr_ty(ptr).kind() else {
            return Err((Projection, e.span));
        };
        if (mutable && !m.is_mut())
            || self.types.expr_ty(e) != inner
            || self.types.type_dependent_def_id(e.hir_id).is_some()
            || !self.types.expr_adjustments(ptr).is_empty()
        {
            return Err((Projection, e.span));
        }
        Ok(base)
    }

    fn destination(&mut self, e: &hir::Expr<'tcx>) -> Check<Target> {
        if matches!(e.kind, E::Unary(hir::UnOp::Deref, _)) {
            self.plain(e)?;
            let place = self.dereference(e, true)?;
            self.charge(place.token);
            Ok(Target {
                place,
                through: true,
            })
        } else {
            let place = self.place(e)?;
            self.changes[place.slot] += 1;
            Ok(Target::direct(place))
        }
    }

    fn local(&self, e: &hir::Expr<'tcx>) -> Check<Place> {
        let E::Path(hir::QPath::Resolved(_, path)) = e.kind else {
            return Err((Projection, e.span));
        };
        let Res::Local(id) = path.res else {
            return Err((Projection, e.span));
        };
        let slot = *self.locals.get(&id).ok_or((Projection, e.span))?;
        let ident = path.segments.last().ok_or((MissingSource, e.span))?.ident;
        if self
            .visible
            .get(ident.name.as_str())
            .and_then(|stack| stack.last())
            != Some(&slot)
        {
            return Err((Name, e.span));
        }
        let token = ident.span;
        Ok(Place {
            slot,
            token: self.file.written(token)?,
        })
    }

    fn generated_call(
        &self,
        e: &hir::Expr<'tcx>,
    ) -> Check<(DefId, &'tcx hir::Expr<'tcx>, &'tcx [hir::Expr<'tcx>])> {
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

    // The ordinary and expanded spellings of the same library
    // call have the same instantiated signature obligation.
    fn container(
        &self,
        e: &hir::Expr<'tcx>,
        f: &hir::Expr<'tcx>,
        args: &[hir::Expr<'tcx>],
        id: DefId,
    ) -> Check<()> {
        let ty::FnDef(def, params) = *self.types.expr_ty(f).kind() else {
            return Err((Call, f.span));
        };
        let boxed = self.cx.is_diagnostic_item(rustc_span::sym::box_new, id);
        // The closed result grammar has already checked the
        // allocator. Match this call's own type argument too.
        let ty::Adt(container, types) = *self.types.expr_ty(e).kind() else {
            return Err((Call, f.span));
        };
        let expected = if boxed {
            Some(container.did()) == self.cx.lang_items().owned_box()
        } else {
            self.cx
                .is_diagnostic_item(rustc_span::sym::Vec, container.did())
        };
        if def != id
            || !expected
            || params.len() != 1
            || args.len() != usize::from(boxed)
            || types.first() != params.first()
            || args
                .first()
                .is_some_and(|arg| Some(self.types.expr_ty(arg)) != params[0].as_type())
        {
            return Err((Call, f.span));
        }
        Ok(())
    }

    fn call(
        &mut self,
        e: &hir::Expr<'tcx>,
        f: &hir::Expr<'tcx>,
        args: &[hir::Expr<'tcx>],
        ty: Kind,
        ungrouped: Site,
    ) -> Check<Form> {
        self.plain(f)?;
        let E::Path(ref q) = f.kind else {
            return Err((Call, f.span));
        };
        let Res::Def(role, id) = self.types.qpath_res(q, f.hir_id) else {
            return Err((Call, f.span));
        };
        if matches!(role, DefKind::Ctor(_, hir::def::CtorKind::Fn)) {
            return self.construction(e, ungrouped);
        }
        let path = self.file.ungrouped(f)?;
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
                if standard_drop(self.cx, q, id) {
                    return Err((DropCall, f.span));
                }
                let local = id.as_local().ok_or((Call, f.span))?;
                signature(self.cx, self.file, local, None).map_err(|(reason, _)| match reason {
                    TypeLimit(..) => (reason, f.span),
                    _ => (Call, f.span),
                })?;
                let values = args
                    .iter()
                    .map(|arg| self.expr(arg, Use::Argument))
                    .collect::<Check<Vec<_>>>()?;
                (values, None)
            }
            DefKind::AssocFn
                if !id.is_local()
                    && (self.cx.is_diagnostic_item(rustc_span::sym::box_new, id)
                        || super::vectors::is_new(self.cx, id)) =>
            {
                self.container(e, f, args, id)?;
                let values = args
                    .iter()
                    .map(|arg| self.expr(arg, Use::Argument))
                    .collect::<Check<Vec<_>>>()?;
                (values, None)
            }
            DefKind::AssocFn
                if args.is_empty()
                    && !id.is_local()
                    && ty == Kind::STRING
                    && self
                        .cx
                        .is_diagnostic_item(rustc_span::Symbol::intern("string_new"), id) =>
            {
                let ty::FnDef(def, params) = *self.types.expr_ty(f).kind() else {
                    return Err((Call, f.span));
                };
                if def != id || !params.is_empty() {
                    return Err((Call, f.span));
                }
                (vec![], None)
            }
            DefKind::AssocFn => {
                let [arg] = args else {
                    return Err((Call, f.span));
                };
                self.plain(arg)?;
                // The special String constructor takes a literal constant
                // directly, without an intermediate reference value.
                if !self.types.expr_adjustments(arg).is_empty() {
                    return Err((Adjustment, arg.span));
                }
                let E::Lit(lit) = arg.kind else {
                    return Err((Call, arg.span));
                };
                if ty != Kind::STRING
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

    fn block(&mut self, block: &'tcx hir::Block<'tcx>, outer: bool, usage: Use) -> Check<Scope> {
        source(self.cx, block.hir_id, block.span)?;
        if block.targeted_by_break || !matches!(block.rules, hir::BlockCheckMode::DefaultBlock) {
            return Err((Block, block.span));
        }
        let mut ranges = self.file.statements(block.span)?;
        let site = ranges.block;
        let mut statements = Vec::new();
        let mut terminal = None;
        for (i, stmt) in block.stmts.iter().enumerate() {
            let here = match stmt.kind {
                S::Semi(e) | S::Expr(e)
                    if stmt.span.from_expansion()
                        && e.span.from_expansion()
                        && !items::candidate(e) =>
                {
                    Invocation::read(self.cx, e.span)?.span()
                }
                S::Semi(e) | S::Expr(e) if items::candidate(e) => stmt.span.source_callsite(),
                _ => stmt.span,
            };
            source(self.cx, stmt.hir_id, here)?;
            let statement = ranges.next(stmt)?;
            let action = match stmt.kind {
                S::Let(l)
                    if matches!(l.pat.kind, hir::PatKind::Wild)
                        && l.els.is_none()
                        && l.ty.is_none()
                        && matches!(l.source, hir::LocalSource::Normal)
                        && l.super_.is_none()
                        && self.cx.hir_parent_iter(stmt.hir_id).any(
                            |(_, n)| matches!(n,hir::Node::Expr(e) if matches!(e.kind,E::Loop(..))),
                        ) =>
                {
                    // A PlaceMention with no branch, no binding and
                    // no new storage. Require a bare, unadjusted name.
                    let expr = l.init.ok_or((Pattern, l.span))?;
                    self.positions.require(
                        expr,
                        super::roles::Entry::Value(super::roles::Input::Finish),
                    )?;
                    let place = self.place(expr)?;
                    source(self.cx, l.pat.hir_id, l.pat.span)?;
                    let pattern = self.file.token(l.pat.span, false)?;
                    self.charge(place.token);
                    self.branching = true;
                    Action::Evaluate(Expr {
                        site: statement,
                        ungrouped: statement,
                        ty: Kind::UNIT,
                        form: Form::Mention {
                            source: place,
                            pattern,
                            body: None,
                        },
                    })
                }
                S::Let(l)
                    if l.els.is_none()
                        && l.super_.is_none()
                        && matches!(l.source, hir::LocalSource::Normal) =>
                {
                    // Reserve the lexical number now. Only a completed let
                    // can be found by a subsequent use of this spelling.
                    let slot = self.bind(l.pat, stmt.span, site)?;
                    if self.bindings[slot].ty.is_reference() {
                        if let Some(ty) = l.ty {
                            reference_type(ty)?;
                        }
                    }
                    let value = l.init.map(|e| self.expr(e, Use::Finish)).transpose()?;
                    if let Some(Expr {
                        ty,
                        form: Form::Block(block),
                        ..
                    }) = &value
                    {
                        if ty.is_mutable_reference()
                            && !matches!(
                                block.outgoing,
                                Some(Outgoing::Reborrow(Forwarding {
                                    kind: BorrowKind::Mutable,
                                    ..
                                }))
                            )
                        {
                            return Err((
                                MutableBlock,
                                l.init.ok_or((Expression, stmt.span))?.span,
                            ));
                        }
                    }
                    self.activate(slot);
                    Action::Let { slot, value }
                }
                S::Semi(e)
                    if outer
                        && i + 1 == block.stmts.len()
                        && block.expr.is_none()
                        && matches!(e.kind, E::Ret(Some(_))) =>
                {
                    terminal = Some((e, statement));
                    break;
                }
                S::Semi(e) | S::Expr(e) => {
                    let value = self.expr(e, Use::Finish)?;
                    if value.ty.is_reference() {
                        let mut leaf = &value;
                        while let Form::Block(frame) = &leaf.form {
                            leaf = frame.tail.as_ref().ok_or((Type, e.span))?;
                        }
                        // A loan needs a binding or an argument. A discarded
                        // copy is still a read, even with no new carrier.
                        if matches!(leaf.form, Form::Borrow { .. } | Form::Share(_)) {
                            return Err((Expression, e.span));
                        }
                    }
                    if value.ty.marked_result() {
                        if !self.file.snippet(statement).ends_with(';') {
                            return Err((UnsupportedStatement, here));
                        }
                        self.discards.push((statement, value.ty.clone()));
                    }
                    Action::Evaluate(value)
                }
                _ => return Err((UnsupportedStatement, stmt.span)),
            };
            let complete = match &action {
                Action::Evaluate(e)
                    if e.ty == Kind::UNIT
                        && matches!(
                            e.form,
                            Form::Choose { .. } | Form::Mention { .. } | Form::Block(_)
                        )
                        && e.site.start == statement.start
                        && self.file.snippet(e.site).ends_with('}') =>
                {
                    e.site
                }
                _ => statement,
            };
            statements.push(Statement {
                site: statement,
                complete,
                action,
            });
        }

        // A direct final return has one operand and no later gap.
        // With a semicolon it was the last statement. Without one
        // it occupies the complete tail, including any parentheses.
        let last = match block.expr {
            Some(e) => Some((e, ranges.tail()?)),
            None => terminal,
        };
        let (tail, enclosure) = if let Some((e, extent)) = last {
            let (operand, enclosure) = match e.kind {
                E::Ret(Some(arg)) if outer => {
                    source(self.cx, e.hir_id, e.span)?;
                    (
                        arg,
                        Enclosure::Terminal {
                            statement: extent,
                            end: self.file.ungrouped(e)?.last,
                        },
                    )
                }
                _ => (e, Enclosure::TailStatement(extent)),
            };
            (Some(self.expr(operand, usage)?), Some(enclosure))
        } else {
            (None, None)
        };
        for s in statements.iter().rev() {
            if let Action::Let { slot, .. } = s.action {
                self.visible
                    .get_mut(&self.bindings[slot].name)
                    .unwrap()
                    .pop();
            }
        }
        Ok(Scope {
            block: site,
            statements,
            tail,
            outgoing: None,
            enclosure,
        })
    }

    fn activate(&mut self, slot: Slot) {
        self.visible
            .entry(self.bindings[slot].name.clone())
            .or_default()
            .push(slot);
    }

    // The HIR of (a, b) = t is itself a block, even in u = ((a, b) = t).
    // Require the delimiters of a source block before naming one.
    fn exclude_block(&self, expr: &hir::Expr<'tcx>, reason: super::Reason) -> Check<()> {
        let E::Block(block, _) = expr.kind else {
            return Ok(());
        };
        if expr.span.from_expansion() {
            return Err((Expansion, expr.span));
        }
        let text = self.file.snippet(self.file.written(block.span)?);
        let synthesized = matches!(
            block.stmts.first().map(|s| &s.kind),
            Some(hir::StmtKind::Let(local))
                if matches!(local.source, hir::LocalSource::AssignDesugar)
        );
        let why = if !synthesized && text.starts_with('{') && text.ends_with('}') {
            reason
        } else {
            Expression
        };
        Err((why, expr.span))
    }

    fn calculation(&mut self, e: &hir::Expr<'tcx>, ty: Kind) -> Check<Form> {
        use hir::BinOpKind as B;
        use Operator as O;
        if self.types.type_dependent_def_id(e.hir_id).is_some() {
            return Err((Expression, e.span));
        }
        let (op, left, right, compound) = match e.kind {
            E::Unary(hir::UnOp::Neg, arg) => {
                let arg = self.expr(arg, Use::Arithmetic)?;
                if arg.ty != ty
                    || !matches!(
                        ty,
                        Kind::Value(Ground::I8)
                            | Kind::Value(Ground::I16)
                            | Kind::Value(Ground::I32)
                            | Kind::Value(Ground::I64)
                            | Kind::Value(Ground::I128)
                            | Kind::Value(Ground::Isize)
                            | Kind::Value(Ground::F32)
                            | Kind::Value(Ground::F64)
                    )
                {
                    return Err((Type, e.span));
                }
                return Ok(Form::Calculate {
                    op: O::Neg,
                    args: vec![arg],
                });
            }
            E::Binary(op, l, r) => (op.node, l, r, false),
            E::AssignOp(op, l, r) => (op.node.into(), l, r, true),
            _ => return Err((Expression, e.span)),
        };
        let op = match op {
            B::Add => O::Add,
            B::Sub => O::Sub,
            B::Mul => O::Mul,
            B::Div => O::Div,
            B::Rem => O::Rem,
            B::Eq => O::Eq,
            B::Ne => O::Ne,
            B::Lt => O::Lt,
            B::Le => O::Le,
            B::Gt => O::Gt,
            B::Ge => O::Ge,
            _ => return Err((Expression, e.span)),
        };
        let comparison = matches!(op, O::Eq | O::Ne | O::Lt | O::Le | O::Gt | O::Ge);
        let input = kind(
            self.cx,
            self.file,
            self.types.hir_owner.def_id,
            self.types.expr_ty(left),
            left.span,
        )?;
        let expected = if comparison {
            Kind::Value(Ground::Bool)
        } else if compound {
            Kind::UNIT
        } else {
            input.clone()
        };
        if ty != expected
            || self.types.expr_ty(left) != self.types.expr_ty(right)
            || input.marked_result()
            || input.is_reference()
            || input == Kind::UNIT
            || (!comparison
                && matches!(input, Kind::Value(Ground::Char) | Kind::Value(Ground::Bool)))
        {
            return Err((Type, e.span));
        }
        if compound {
            self.exclude_block(right, BlockAssignment)?;
            let base = self.pending.len();
            let value = Box::new(self.expr(right, Use::Arithmetic)?);
            // The implicit target read is here, after the RHS.
            // Only inputs of this update finish before its own write.
            self.finish(base)?;
            let target = self.destination(left)?;
            Ok(Form::Update { target, op, value })
        } else {
            Ok(Form::Calculate {
                op,
                args: vec![
                    self.expr(left, Use::Arithmetic)?,
                    self.expr(right, Use::Arithmetic)?,
                ],
            })
        }
    }

    fn bits(&self, lit: rustc_ast::LitKind, ty: Ty<'tcx>, neg: bool, at: Span) -> Check<u128> {
        let env = ty::TypingEnv::non_body_analysis(self.cx, self.types.hir_owner.def_id);
        self.cx
            .at(at)
            .lit_to_const(ty::LitToConstInput {
                lit,
                ty: Some(ty),
                neg,
            })
            .and_then(|n| n.try_to_bits(self.cx, env))
            .ok_or((Expression, at))
    }

    fn expr(&mut self, e: &hir::Expr<'tcx>, usage: Use) -> Check<Expr> {
        if items::candidate(e) {
            return self.for_loop(e);
        }
        if e.span.from_expansion() {
            return match Invocation::read(self.cx, e.span)? {
                Invocation::Format(inv) => self.format(e, inv),
                Invocation::Vector(inv) => self.vector(e, inv),
            };
        }
        if let E::Loop(inner, _, hir::LoopSource::Loop, _) = e.kind {
            return self.plain_loop(e, inner);
        }
        if let E::Break(d, None) | E::Continue(d) = e.kind {
            return self.leaving(e, d);
        }
        let base = self.pending.len();
        let never = self.types.expr_ty(e).is_never()
            && matches!(e.kind, E::Block(..) | E::If(..) | E::Match(..));
        let ty = if never {
            self.exiting(e)?;
            Kind::UNIT
        } else {
            kind(
                self.cx,
                self.file,
                self.types.hir_owner.def_id,
                self.types.expr_ty(e),
                e.span,
            )?
        };
        let enclosing =
            ty.is_reference() && matches!(e.kind, E::If(..) | E::Match(..) | E::Block(_, None));
        if ty.is_mutable_reference() && !enclosing
            || matches!(e.kind, E::AddrOf(hir::BorrowKind::Ref, ..))
        {
            return self.reference(e, ty);
        }
        let outgoing = if enclosing && !self.types.expr_adjustments(e).is_empty() {
            Some(self.outgoing(e, &ty)?)
        } else {
            None
        };
        let site = if outgoing.is_some() || never {
            self.file.written(e.span)?
        } else {
            self.plain(e)?
        };
        let ungrouped = self.file.ungrouped(e)?;
        let mut form = match e.kind {
            E::Path(ref q)
                if matches!(
                    self.types.qpath_res(q, e.hir_id),
                    Res::Def(DefKind::Ctor(_, hir::def::CtorKind::Const), _)
                ) =>
            {
                self.construction(e, ungrouped)?
            }
            E::Path(_) => {
                let place = self.place(e)?;
                if usage == Use::Arithmetic {
                    if self.exposed.contains(&place.slot) {
                        self.charge(place.token);
                    }
                    self.pending
                        .push((place.slot, self.changes[place.slot], e.span));
                } else {
                    self.charge(place.token);
                }
                Form::Read(place)
            }
            E::Unary(hir::UnOp::Deref, _) if !ty.moves() && !ty.is_reference() => {
                let place = self.dereference(e, false)?;
                self.charge(place.token);
                Form::Load(place)
            }
            E::Lit(lit) => Form::Literal(self.file.written(lit.span)?),
            E::Tup([]) => Form::Literal(ungrouped),
            E::Tup(_) | E::Struct(_, _, hir::StructTailExpr::None) => {
                self.construction(e, ungrouped)?
            }
            E::Unary(hir::UnOp::Neg, arg) if matches!(arg.kind, E::Lit(_)) => {
                self.plain(arg)?;
                // The leading minus dates the value. Include its
                // operand in the link, even when it starts later.
                Form::Literal(ungrouped)
            }
            E::Unary(hir::UnOp::Neg, _) | E::Binary(..) | E::AssignOp(..) => {
                self.calculation(e, ty.clone())?
            }
            // Replacement of a value after an inner close cannot
            // share a row with a move made before that close.
            E::Assign(left, right, _) => {
                if !right.span.from_expansion() {
                    self.exclude_block(right, BlockAssignment)?;
                }
                let value = Box::new(self.expr(right, Use::Finish)?);
                let target = self.destination(left)?;
                Form::Assign { value, target }
            }
            E::Call(f, args) => self.call(e, f, args, ty.clone(), ungrouped)?,
            E::MethodCall(..) => self.method(e, ty.clone())?,
            E::Block(b, None) => Form::Block(Box::new(self.block(b, false, usage)?)),
            E::Block(..) => return Err((Block, e.span)),
            E::If(test, yes, no) => self.conditional(e.span, ungrouped, test, yes, no)?,
            E::Match(test, arms, hir::MatchSource::Normal) => {
                self.matching(e.span, ungrouped, test, arms)?
            }
            E::Match(_, _, hir::MatchSource::Postfix) => return Err((Match, e.span)),
            E::Loop(generated, _, hir::LoopSource::While, _) => {
                self.iteration(e, site, ungrouped, generated)?
            }
            E::Match(..) | E::Loop(..) | E::Break(..) | E::Continue(..) | E::Ret(..) => {
                return Err((Branch, e.span))
            }
            _ => return Err((Expression, e.span)),
        };
        match &mut form {
            Form::Block(block) if enclosing => {
                if block.tail.as_ref().map(|t| &t.ty) != Some(&ty) {
                    return Err((Adjustment, e.span));
                }
                block.outgoing = outgoing;
            }
            Form::Choose {
                outgoing: finish, ..
            } => *finish = outgoing,
            _ if outgoing.is_some() => return Err((Adjustment, e.span)),
            _ => {}
        }
        // An opaque mutable call can have changed an owner even
        // though rustc records no installation in the caller's slot.
        if let Form::Call { args, .. } = &form {
            for arg in args {
                if let Form::Borrow { source, access, .. } = arg.form {
                    if !access.through && access.kind != BorrowKind::Shared {
                        self.changes[source.slot] += 1;
                    }
                }
            }
        }
        // A whole result has a transfer even when forwarded to another
        // call. A scalar result may have no intervening sign at all.
        if usage == Use::Finish || ty.marked_result() {
            self.finish(base)?;
        }
        Ok(Expr {
            site,
            ungrouped,
            ty,
            form,
        })
    }
}

#[cfg(test)]
pub(super) fn read(tcx: TyCtxt<'_>, file: &File, def: LocalDefId) -> Check<Function> {
    at_positions(
        tcx,
        file,
        def,
        &super::roles::Positions::read(tcx.hir_body_owned_by(def)),
    )
}

pub(super) fn at_positions(
    tcx: TyCtxt<'_>,
    file: &File,
    def: LocalDefId,
    positions: &super::roles::Positions,
) -> Check<Function> {
    let mut bangs = BTreeSet::new();
    let result = signature(tcx, file, def, Some(&mut bangs))?;
    let body = tcx.hir_body_owned_by(def);
    if let ControlFlow::Break(at) = WrittenTypes::new(tcx).visit_body(body) {
        return Err((Type, at));
    }
    let mut r = Reader {
        positions,
        iteration: None,
        breaks: Vec::new(),
        continues: Vec::new(),
        bangs,
        branching: false,
        cx: tcx,
        types: tcx.typeck(def),
        file,
        visible: HashMap::new(),
        discards: vec![],
        locals: HashMap::new(),
        bindings: Vec::new(),
        transfers: BTreeMap::new(),
        changes: vec![],
        exposed: BTreeSet::new(),
        pending: vec![],
    };
    let e = body.value;
    positions.require(e, super::roles::Entry::Body)?;
    source(tcx, e.hir_id, e.span)?;
    let E::Block(block, None) = e.kind else {
        return Err((Block, e.span));
    };
    let site = file.written(block.span)?;
    for param in body.params {
        let slot = r.bind(param.pat, param.span, site)?;
        r.activate(slot);
        r.charge(r.bindings[slot].token);
    }
    let scope = r.block(block, true, Use::Finish)?;
    let mut iteration = r.iteration.take();
    if let Some(s) = &mut iteration {
        iteration::locate(&scope, s, block.span)?;
    }
    if !r.bangs.is_empty() {
        return Err((Expansion, block.span));
    }
    use ty::adjustment::{Adjust, Adjustment as Coercion};
    let diverges = iteration.as_ref().is_some_and(|s| s.diverges());
    // The pin erases NeverToAny from ! to ! in THIR. It can still
    // occur on the outer block, even when the tail itself has type !.
    match r.types.expr_adjustments(e) {
        [] => {}
        [Coercion {
            kind: Adjust::NeverToAny,
            target,
        }] if diverges
            && result == Kind::NEVER
            && r.types.expr_ty(e).is_never()
            && target.is_never() => {}
        [Coercion {
            kind: Adjust::NeverToAny,
            target,
        }] if (scope.return_end().is_some()
            || iteration
                .as_ref()
                .is_some_and(|s| s.diverges() && scope.tail.is_none()))
            && r.types.expr_ty(e).is_never()
            && kind(tcx, file, def, *target, e.span)? == result => {}
        _ => return Err((Adjustment, e.span)),
    }
    if result == Kind::NEVER && !diverges {
        return Err((Type, block.span));
    }
    if diverges {
        let last = block.expr.unwrap_or(e);
        let valid = match r.types.expr_adjustments(last) {
            [] => result == Kind::NEVER,
            [Coercion {
                kind: Adjust::NeverToAny,
                target,
            }] if target.is_never() => result == Kind::NEVER,
            [Coercion {
                kind: Adjust::NeverToAny,
                target,
            }] => kind(tcx, file, def, *target, last.span)? == result,
            _ => false,
        };
        if !valid {
            return Err((Adjustment, last.span));
        }
    } else if scope.tail.as_ref().is_some_and(|e| e.ty != result) {
        return Err((Type, block.span));
    }
    let ways = if r.branching {
        branches::check(&scope, block, iteration.as_ref())?
    } else {
        1
    };
    let busiest = r
        .transfers
        .into_iter()
        .max_by_key(|&(line, n)| (n, std::cmp::Reverse(line)));
    let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, var) in r.bindings.iter().enumerate() {
        by_name.entry(var.name.clone()).or_default().push(i);
    }
    for slots in by_name.into_values().filter(|v| v.len() > 1) {
        for (rank, i) in slots.into_iter().enumerate() {
            r.bindings[i]
                .label
                .push_str(&super::words::number(rank + 1));
        }
    }
    let block = scope.block;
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
        ways,
        iteration,
        body: scope,
        discards: r.discards,
        in_comment,
        result,
        parameters: body.params.len(),
        bindings: r.bindings,
        busiest,
    })
}
