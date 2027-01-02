//! Eliminate everything except the written language of moves.
//! This walk reads neither the MIR nor the other decision.
mod application;
pub(super) use application::Application;
mod borrowing;
mod branches;
pub(super) use branches::covered;
mod construction;
mod format;
mod indexing;
mod interface;
mod patterns;
use interface::signature;
pub(super) use patterns::Unpack;
mod vector;

use super::expansion::Invocation;
use super::roles::Entry;
use rustc_hir::def_id::DefId;

use super::history::{
    Access, BorrowKind, Constant, Family, Field, Member, Selection, Shape, SliceRange, Subject,
};
use super::words::{FieldLimit, Ground};
use super::{history::Operator, Check, File, Kind, LocalDefId, Reason::*, Site, Span, TyCtxt};
use super::{Interfaces, Signature};
use rustc_hir::{
    self as hir,
    def::{DefKind, Res},
    intravisit::{Visitor, VisitorExt},
    ExprKind as E, PatKind as P, StmtKind as S,
};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use rustc_middle::ty::{self, Ty};
use rustc_span::BytePos;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::ControlFlow;

pub(super) use super::answer::Slot;

// Pattern keys and scalar constructor inputs use the same
// truncation and sign convention, including usize on this target.
fn bits<'tcx>(
    tcx: TyCtxt<'tcx>,
    owner: LocalDefId,
    lit: rustc_ast::LitKind,
    ty: Ty<'tcx>,
    neg: bool,
    at: Span,
) -> Option<u128> {
    let env = ty::TypingEnv::non_body_analysis(tcx, owner);
    tcx.at(at)
        .lit_to_const(ty::LitToConstInput {
            lit,
            ty: Some(ty),
            neg,
        })
        .and_then(|n| n.try_to_bits(tcx, env))
}

#[derive(Serialize)]
pub(super) struct Function {
    #[serde(skip)]
    pub ways: usize,
    pub interfaces: Interfaces,
    /// The receiver is an operand, outside the written argument list.
    #[serde(skip)]
    pub dot_calls: BTreeSet<usize>,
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
    /// Extra places to insert a statement, even in a run of `();`
    /// which may require no MIR locations at all.
    #[serde(skip)]
    pub inline: usize,
}

impl Function {
    // The address space of an event also includes discarded
    // values and other results without a written binding.
    pub fn test_address(&self, s: Slot) -> bool {
        self.bindings.get(s).is_some_and(Binding::test_address)
    }
}

#[derive(Serialize)]
pub(super) struct Scope {
    pub block: Site,
    pub statements: Vec<Statement>,
    pub tail: Option<Expr>,
    /// Reborrow the value of a block. A function's final adjustment
    /// supplies the return place before its own outer scope closes.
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
    /// This slot holds the unnamed subject of a decision. Its token
    /// is the operator or the last token of the owned expression.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<Site>,
    #[serde(skip)]
    pub label: String,
    #[serde(skip)]
    pub spelling: String,
    #[serde(skip)]
    pub declared: Site,
    #[serde(skip)]
    pub scope: Site,
    #[serde(skip)]
    pub last: Site,
    pub token: Site,
    pub ty: Kind,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Member>,
    pub mutable: bool,
}

impl Binding {
    pub fn result_subject(&self) -> bool {
        self.subject.is_some() && !self.ty.is_reference()
    }
    pub fn test_address(&self) -> bool {
        self.subject.is_some() && self.ty.is_reference()
    }
    /// Selected places behind a reference have edit answers and
    /// names. Their receipts, move paths and glue belong elsewhere.
    pub fn owned(&self) -> &[Member] {
        if self.ty.is_reference() {
            &[]
        } else {
            &self.members
        }
    }
    /// A move crosses every strict ancestor of a field. Even
    /// the last use cannot take a field out of a Drop type.
    pub fn drop_owner(&self, index: usize) -> Option<&[usize]> {
        self.members
            .enclosing_destructor(index)
            .map(|i| self.members[i].path.as_slice())
            .or_else(|| self.ty.destructor().then_some(&[]))
    }
    pub fn fields_mutable(&self) -> bool {
        match self.ty {
            Kind::Value(_) => self.mutable,
            Kind::Mutable(_) => true,
            Kind::Shared(_) => false,
        }
    }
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
    Unpack(Unpack),
    Evaluate(Expr),
}

#[derive(Serialize)]
pub(super) struct Expr {
    pub site: Site,
    /// The operation itself, without surrounding grouping. An
    /// implicit Index call ends inside the enclosing reborrow.
    #[serde(skip)]
    pub ungrouped: Site,
    pub ty: Kind,
    pub form: Form,
}

impl Expr {
    // A pure test reads only Copy values. No test or intervening
    // statement can change the receipt of a returned parameter.
    fn test_only(&self) -> bool {
        !self.ty.moves()
            && !self.ty.is_reference()
            && match &self.form {
                Form::Literal(_) | Form::Read { .. } | Form::Load { .. } => true,
                Form::Calculate { args, .. } => args.iter().all(Self::test_only),
                _ => false,
            }
    }

    fn parameter_reborrow(&self, parameters: &[Binding]) -> bool {
        let supplies = |e: &Expr| e.ty == self.ty && e.parameter_reborrow(parameters);
        match &self.form {
            Form::Block(b) => {
                b.statements.is_empty()
                    && b.return_end().is_none()
                    && b.tail.as_ref().is_some_and(supplies)
            }
            Form::Choose {
                setup, test, arms, ..
            } => {
                setup.is_none()
                    && test.test_only()
                    && arms.iter().all(|a| a.body.as_ref().is_some_and(supplies))
            }
            Form::Borrow { source, access, .. } => {
                access.through
                    && access.kind == BorrowKind::Mutable
                    && parameters.get(source.slot).is_some_and(|b| b.ty == self.ty)
            }
            _ => false,
        }
    }

    // The exact &String to &str adjustment can sit on braces.
    // The block delivers its tail, and that expression still owns
    // the source token, the loan and any written call signature.
    fn into_slice(mut self, at: Span) -> Check<Self> {
        if self.ty != Kind::Shared(Ground::String) {
            return Err((Adjustment, at));
        }
        match &mut self.form {
            Form::Block(block) => {
                let tail = block.tail.take().ok_or((Adjustment, at))?;
                block.tail = Some(tail.into_slice(at)?);
            }
            // One leaf supplies the block on each visit. The test
            // and statements on the way keep their own types.
            Form::Choose { arms, .. } => {
                for arm in arms {
                    let tail = arm.body.take().ok_or((Adjustment, at))?;
                    arm.body = Some(tail.into_slice(at)?);
                }
            }
            Form::Borrow { .. }
            | Form::Read { .. }
            | Form::BorrowTemporary(_)
            | Form::Call { .. }
            | Form::Share { .. } => {
                return Ok(Self {
                    site: self.site,
                    ungrouped: self.ungrouped,
                    ty: Kind::STR,
                    form: Form::Slice(Box::new(self)),
                });
            }
            _ => return Err((Adjustment, at)),
        }
        self.ty = Kind::STR;
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Place {
    pub slot: Slot,
    pub token: Site,
    /// In a pattern the same subject can supply several operations,
    /// even two shared borrows of the whole. The receiving identifier
    /// identifies this one. The spelling stays with the subject.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receiver: Option<Site>,
    /// A selected arm receives its inputs on entry, after dispatch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrival: Option<Site>,
}
impl Place {
    pub fn named(slot: Slot, token: Site) -> Self {
        Self {
            slot,
            token,
            receiver: None,
            arrival: None,
        }
    }
    pub fn supplying(self, receiver: Site) -> Self {
        Self {
            receiver: Some(receiver),
            ..self
        }
    }
    pub fn date(self) -> Site {
        self.arrival.unwrap_or(self.token)
    }
    pub fn occurrence(self) -> Site {
        self.receiver.unwrap_or(self.token)
    }
}

/// The source reader resolves a field. The instruction reader gets
/// only its token from the assignment outline and resolves it in MIR.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Target<F = Selection> {
    #[serde(flatten)]
    pub place: Place,
    #[serde(flatten)]
    pub path: TargetPath<F>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TargetPath<F> {
    Binding,
    Through(Option<F>),
    Field(F),
}

// Keep the trace of a binding or pointer store unchanged.
impl<F: Serialize> Serialize for TargetPath<F> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        match self {
            Self::Binding => {}
            Self::Through(field) => {
                map.serialize_entry("through", &true)?;
                if let Some(f) = field {
                    map.serialize_entry("field", f)?;
                }
            }
            Self::Field(f) => map.serialize_entry("field", f)?,
        }
        map.end()
    }
}

impl<F> Target<F> {
    pub fn direct(place: Place) -> Self {
        Self {
            place,
            path: TargetPath::Binding,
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

// On a failed two-bound test the second comparison is optional.
// This is a prefix of one decision chain, before route enumeration.
#[derive(Clone, Serialize)]
pub(super) struct Stage {
    pub test: super::history::Probe,
    pub optional: bool,
}

/// A candidate ends in one installation sequence, which
/// can be common to several candidates of the same arm.
#[derive(Serialize)]
pub(super) struct Candidate {
    pub selector: super::history::Selector,
    pub checks: Vec<Stage>,
}

impl Candidate {
    pub fn ways(&self) -> usize {
        1 << self.checks.iter().filter(|s| s.optional).count()
    }
}

#[derive(Serialize)]
pub(super) struct Alternative {
    pub label: super::history::Label,
    /// Only decisions that need more than one trial per
    /// arm or perform bound comparisons need a plan.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<Candidate>,
    pub body: Option<Expr>,
}

impl Alternative {
    pub fn ways(&self) -> usize {
        self.candidates
            .iter()
            .map(Candidate::ways)
            .sum::<usize>()
            .max(1)
    }
}

// Only the first variant lends a named place to the formatter.
// The second lends private storage after the call has finished.
#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum FormatInput {
    Address {
        #[serde(flatten)]
        source: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
    },
    Scalar(Box<Expr>),
}

#[derive(Serialize)]
pub(super) enum Form {
    Arm {
        scope: Site,
        plan: Unpack,
        body: Box<Expr>,
    },
    Choose {
        /// The switch can test the inner operand of one or more
        /// written ! operators. Retain the complete condition too.
        #[serde(skip_serializing_if = "Option::is_none")]
        negated: Option<Site>,
        #[serde(skip_serializing_if = "Option::is_none")]
        setup: Option<Box<patterns::Installation>>,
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
    Read {
        #[serde(flatten)]
        source: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
    },
    Share {
        #[serde(flatten)]
        source: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
    },
    Load {
        #[serde(flatten)]
        source: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
    },
    /// A direct let copies through the reference returned by Index.
    Element(Box<Expr>),
    Borrow {
        #[serde(flatten)]
        source: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
        #[serde(skip_serializing_if = "Access::direct_shared")]
        access: Access,
        #[serde(skip_serializing_if = "Option::is_none")]
        forward: Option<Forwarding>,
    },
    /// A whole String is kept until this statement ends.
    BorrowTemporary(Box<Expr>),
    /// The operand still has its own type &String.
    Slice(Box<Expr>),
    Assign {
        target: Target,
        // Includes grouping that expansion can strip from value.site.
        #[serde(skip)]
        rhs: Site,
        value: Box<Expr>,
    },
    Format {
        path: Site,
        definition: String,
        args: Vec<FormatInput>,
        format: super::formatting::Format,
    },
    Call {
        path: Site,
        definition: String,
        args: Vec<Expr>,
        /// The binding supplying String::as_str, by borrow or copy.
        #[serde(skip_serializing_if = "Option::is_none")]
        slice_of: Option<Slot>,
        #[serde(skip_serializing_if = "Option::is_none")]
        range: Option<SliceRange>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        selected: Vec<usize>,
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

// Give a boundary reason only at a declaration where the type
// can be recovered independently from that binding.
fn binding_kind<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    owner: LocalDefId,
    t: Ty<'tcx>,
    at: Span,
) -> Check<Kind> {
    kind(tcx, file, owner, t, at).map_err(|err| {
        if matches!(err.0, Type) && !at.from_expansion() {
            if let ty::Adt(d, args) = *t.peel_refs().kind() {
                if d.is_struct()
                    && d.did().is_local()
                    && d.non_enum_variant()
                        .fields
                        .iter()
                        .take(super::whole::GRAPH)
                        .any(|f| f.ty(tcx, args).is_ref())
                {
                    return (FieldUse(FieldLimit::Reference), at);
                }
            }
        }
        err
    })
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

pub(super) fn ordinary_header(sig: &hir::FnSig<'_>) -> bool {
    sig.decl.opt_delegation_sig_id().is_none()
        && sig.header.is_safe()
        && !sig.header.is_const()
        && !sig.header.is_async()
        && sig.header.abi == rustc_abi::ExternAbi::Rust
        && !sig.decl.c_variadic()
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
    Element,
    Return,
    Finish,
    MethodStatement(Site),
    Field,
    Argument,
    Arithmetic,
}

// Keep track of an outstanding reborrow through a mutable pointer
// across copies, slice adjustments and block exits. Reading a shared
// result does not require a choice among its possible input places.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Supplier {
    Direct,
    ThroughMutable,
}

impl Reader<'_, '_> {
    // Admit a shared result through &mut only for a direct standard
    // operation. Its receiver has a fresh shared loan, and any bounds
    // are ordinary scalar copies. Nothing else may borrow the input.
    fn returned_view(&self, node: &hir::Expr<'_>, value: &Expr) -> bool {
        let Form::Call { args, selected, .. } = &value.form else {
            return false;
        };
        let operation = match node.kind {
            E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, p) => {
                matches!(p.kind, E::Index(..))
            }
            E::MethodCall(..) => self
                .types
                .type_dependent_def_id(node.hir_id)
                .is_some_and(|id| {
                    !id.is_local()
                        && (self.on_str(id)
                            || self.cx.is_diagnostic_item(
                                rustc_span::Symbol::intern("string_as_str"),
                                id,
                            ))
                }),
            _ => false,
        };
        let Some((receiver, bounds)) = args.split_first() else {
            return false;
        };
        operation
            && selected == &[0]
            && self.shared_input(receiver)
            && self.supplier(receiver) == Supplier::ThroughMutable
            && self
                .bindings
                .iter()
                .all(|b| b.ty.is_mutable_reference() || b.ty == Kind::Value(Ground::Usize))
            && bounds
                .iter()
                .all(|e| matches!(e.form, Form::Read { field: None, .. } | Form::Literal(_)))
    }

    // A fresh shared issue has a dated edge of its own to the
    // formal input. The place can be reached through a mutable
    // reference. This is different from passing a mutable borrow.
    fn shared_input(&self, e: &Expr) -> bool {
        if self.supplier(e) == Supplier::Direct {
            return true;
        }
        let base = match &e.form {
            Form::Slice(inner) => inner,
            _ => e,
        };
        matches!(&base.form, Form::Borrow { source, access, forward: None, .. }
            if access.through && access.kind == BorrowKind::Shared
                && self.bindings[source.slot].ty.is_mutable_reference()
                && matches!(base.ty, Kind::Shared(_)))
    }

    fn supplier(&self, mut e: &Expr) -> Supplier {
        while e.ty.is_reference() {
            if e.ty.is_mutable_reference() {
                return Supplier::ThroughMutable;
            }
            match &e.form {
                Form::Block(block) => match block.tail.as_ref() {
                    Some(tail) => e = tail,
                    None => break,
                },
                Form::Slice(inner) => e = inner,
                Form::Read { source: p, .. } | Form::Share { source: p, .. } => {
                    return self.suppliers[p.slot]
                }
                Form::Borrow {
                    access, forward, ..
                } if access.through || forward.is_some() || access.kind != BorrowKind::Shared => {
                    return Supplier::ThroughMutable;
                }
                _ => break,
            }
        }
        Supplier::Direct
    }
}

pub(super) fn standard_drop(tcx: TyCtxt<'_>, q: &hir::QPath<'_>, id: DefId) -> bool {
    !id.is_local()
        && tcx.is_diagnostic_item(rustc_span::sym::mem_drop, id)
        && matches!(q, hir::QPath::Resolved(_, p)
                    if p.segments.last().is_some_and(|s| s.ident.name == rustc_span::sym::drop))
}

/// The outer adjustment belongs to the role. Every role checks the
/// same base, definition, field index, result type and source tokens.
#[derive(Clone, Copy, PartialEq)]
enum FieldRole {
    Value,
    Target,
    Address(BorrowKind),
    Receiver(BorrowKind),
    Format,
}

impl FieldRole {
    fn writable(self) -> bool {
        match self {
            Self::Target => true,
            Self::Address(k) | Self::Receiver(k) => k != BorrowKind::Shared,
            Self::Value | Self::Format => false,
        }
    }
}

// A numerical operand must still denote its input at delivery.
// Replacement or a mutable grant touches exactly the overlapping
// places, including the parent.
struct Changes {
    last: usize,
    fields: Vec<usize>,
}

impl Changes {
    fn write(&mut self, members: &[Member], field: Option<usize>) {
        self.last += 1;
        for (i, stamp) in self.fields.iter_mut().enumerate() {
            if members.meet(field, Some(i)) {
                *stamp = self.last;
            }
        }
    }

    fn at(&self, field: Option<usize>) -> usize {
        field.map_or(self.last, |i| self.fields[i])
    }
}

struct Reader<'a, 'tcx> {
    positions: &'a super::roles::Positions,
    parameters: usize,
    suppliers: Vec<Supplier>,
    interfaces: Interfaces,
    dot_calls: BTreeSet<usize>,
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
    inline: usize,
    changes: Vec<Changes>,
    // Most recent direct assignment to each mutable reference.
    // Indexed by binding even inside a scope that shadows a name.
    reassigned: HashMap<Slot, (Site, Span)>,
    // A later numerical read can be the first conflict on a
    // pointer. Reserve room for its mark even inside a calculation.
    exposed: BTreeSet<Slot>,
    pending: Vec<(Subject, usize, Span)>,
}

impl<'tcx> Reader<'_, 'tcx> {
    // A nested statement delivers only its own inputs. A read
    // waiting in an earlier operand survives that whole statement.
    fn finish(&mut self, base: usize) -> Check<()> {
        for (place, version, span) in self.pending.drain(base..) {
            if self.changes[place.slot].at(place.field) != version {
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
        let P::Binding(hir::BindingMode(hir::ByRef::No, _), _, _, None) = p.kind else {
            if matches!(p.kind, P::Struct(..)) {
                return Err((FieldUse(FieldLimit::Pattern), p.span));
            }
            return Err((Pattern, p.span));
        };
        self.declare(p, self.file.written(declared)?, scope)
    }

    fn declare(&mut self, p: &hir::Pat<'tcx>, declared: Site, scope: Site) -> Check<Slot> {
        let P::Binding(_, id, ident, _) = p.kind else {
            return Err((Pattern, p.span));
        };
        let hir::BindingMode(_, mode) = *self
            .types
            .pat_binding_modes()
            .get(p.hir_id)
            .ok_or((Pattern, p.span))?;
        let slot = self.bindings.len();
        let name = ident.name.to_string();
        if self.locals.insert(id, slot).is_some() {
            return Err((Name, p.span));
        }
        self.suppliers.push(Supplier::Direct);
        self.bindings.push(Binding {
            subject: None,
            name,
            declared,
            scope,
            last: self.file.final_token(scope),
            label: ident.to_string(),
            spelling: ident.to_string(),
            token: self.file.written(ident.span)?,
            ty: binding_kind(
                self.cx,
                self.file,
                self.types.hir_owner.def_id,
                self.types.pat_ty(p),
                p.span,
            )?,
            members: super::whole::members(
                self.cx,
                self.types.hir_owner.def_id,
                self.types.pat_ty(p),
                ident.name,
                p.span,
                false,
            )?,
            mutable: mode == hir::Mutability::Mut,
        });
        self.changes.push(Changes {
            last: 0,
            fields: vec![0; self.bindings[slot].members.len()],
        });
        Ok(slot)
    }

    // Coercing &String to &str has one built-in dereference, one
    // overloaded shared dereference of String itself and a shared
    // reborrow of str. Reject extra steps or a user-defined owner.
    fn string_slice(&self, e: &hir::Expr<'tcx>) -> bool {
        use ty::adjustment::{
            Adjust, Adjustment as Step, AutoBorrow, AutoBorrowMutability, DerefAdjustKind,
        };
        let [Step {
            kind: Adjust::Deref(DerefAdjustKind::Builtin),
            target: owner,
        }, Step {
            kind: Adjust::Deref(DerefAdjustKind::Overloaded(op)),
            target: view,
        }, Step {
            kind: Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not)),
            target,
        }] = self.types.expr_adjustments(e)
        else {
            return false;
        };
        op.mutbl == hir::Mutability::Not
            && matches!(self.types.expr_ty(e).kind(),ty::Ref(_,inner,hir::Mutability::Not) if inner==owner)
            && matches!(owner.kind(),ty::Adt(def,args) if args.is_empty() && Some(def.did())==self.cx.lang_items().string())
            && view.is_str()
            && matches!(target.kind(),ty::Ref(_,inner,hir::Mutability::Not) if inner==view)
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
        self.positions.require(ptr, Entry::Path)?;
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

    fn selection(&self, e: &hir::Expr<'tcx>, role: FieldRole) -> Check<(Place, Selection)> {
        // A field used as the base of another field extends the
        // projection. It does not produce a value or a separate loan.
        let mut links = vec![];
        let mut base = e;
        while let E::Field(inner, name) = base.kind {
            source(self.cx, base.hir_id, base.span)?;
            if !links.is_empty() && !self.types.expr_adjustments(base).is_empty() {
                return Err(self.field_limit(links.last().map(|&(outer, _)| outer).unwrap()));
            }
            if !links.is_empty() {
                self.positions.require(base, Entry::Prefix)?;
            }
            links.push((base, name));
            base = inner;
        }
        let why = || self.field_limit(links.last().unwrap().0);
        // receiver() has already checked the final autoref against
        // the instantiated Self. Other uses take the place as written.
        if !matches!(role, FieldRole::Receiver(_)) {
            self.plain(e)?;
        }
        use ty::adjustment::{Adjust, Adjustment as Step, DerefAdjustKind};
        // The base has its own adjustments, distinct from an
        // autoref of the selected field. Check every dereference.
        let (source, record) = match (base.kind, self.types.expr_adjustments(base)) {
            (E::Path(hir::QPath::Resolved(_, p)), steps) if matches!(p.res, Res::Local(_)) => {
                let raw = self.types.expr_ty(base);
                match (*raw.kind(), steps) {
                    (ty::Adt(..) | ty::Tuple(..), []) => (self.place(base)?, raw),
                    (
                        ty::Ref(_, inner, m),
                        [Step {
                            kind: Adjust::Deref(DerefAdjustKind::Builtin),
                            target,
                        }],
                    ) if inner == *target && (!role.writable() || m.is_mut()) => {
                        source(self.cx, base.hir_id, base.span)?;
                        (self.local(base)?, inner)
                    }
                    _ => return Err(why()),
                }
            }
            (E::Unary(hir::UnOp::Deref, ptr), []) if matches!(ptr.kind, E::Path(hir::QPath::Resolved(_,p)) if matches!(p.res,Res::Local(_))) =>
            {
                self.plain(base)?;
                let p = self.dereference(base, role.writable()).map_err(|_| why())?;
                (p, self.types.expr_ty(base))
            }
            _ => return Err(why()),
        };
        self.positions.require(
            base,
            if matches!(base.kind, E::Path(..)) {
                Entry::Path
            } else {
                Entry::Prefix
            },
        )?;
        let binding = &self.bindings[source.slot];
        if role.writable() && !binding.fields_mutable() {
            return Err((Projection, e.span));
        }
        let mut parent = record;
        let mut path = Vec::new();
        let mut prefix = Vec::new();
        let mut spelling = String::new();
        let mut definition = None;
        let direct_format =
            links.len() == 1 && role == FieldRole::Format && !binding.ty.is_reference();
        for (link, name) in links.into_iter().rev() {
            if !direct_format && matches!(*parent.kind(),ty::Adt(d,_) if d.repr().packed()) {
                return Err((FieldUse(FieldLimit::Packed), link.span));
            }
            let index = self.types.field_index(link.hir_id);
            let member = super::whole::component(self.cx, parent, index.index())
                .ok_or_else(|| self.field_limit(link))?;
            parent = self.types.expr_ty(link);
            if member.name != name.name || member.ty != parent || parent.is_ref() {
                return Err((Projection, link.span));
            }
            definition = member.declaration.map(|d| d.index.as_u32());
            path.push(index.index());
            let token = self.file.written(name.span)?;
            if !prefix.is_empty() {
                spelling.push('.');
            }
            spelling.push_str(self.file.snippet(token));
            let measured = self.file.snippet(source.token).len() + 1 + spelling.len();
            if measured > Selection::MAX_BYTES {
                return Err((SelectionLimit(measured), link.span));
            }
            prefix.push(token);
        }
        let token = prefix.pop().ok_or((Projection, e.span))?;
        let ty = kind(
            self.cx,
            self.file,
            self.types.hir_owner.def_id,
            parent,
            e.span,
        )?;
        let index = if binding.members.is_empty() && direct_format {
            path[0]
        } else {
            binding
                .members
                .index_of(&path)
                .ok_or((Projection, e.span))?
        };
        Ok((
            source,
            Selection {
                path,
                prefix,
                definition,
                index,
                token,
                spelling,
                ty,
            },
        ))
    }

    fn field_limit(&self, e: &hir::Expr<'tcx>) -> (super::Reason, Span) {
        let E::Field(base, _) = e.kind else {
            return (Projection, e.span);
        };
        if e.span.from_expansion() {
            return (Expansion, e.span);
        }
        // Using one built-in dereference on a local is ordinary.
        // The enclosing construct can still be outside (e.g. it
        // wants this selection where only a name is allowed).
        use ty::adjustment::{Adjust, Adjustment, DerefAdjustKind};
        let ptr = match (base.kind, self.types.expr_adjustments(base)) {
            (E::Unary(hir::UnOp::Deref, p), [])
                if self.types.type_dependent_def_id(base.hir_id).is_none()
                    && self.types.expr_adjustments(p).is_empty() =>
            {
                Some(p)
            }
            (
                _,
                [Adjustment {
                    kind: Adjust::Deref(DerefAdjustKind::Builtin),
                    ..
                }],
            ) => Some(base),
            _ => None,
        };
        if ptr.is_some_and(|p| matches!(self.types.expr_ty(p).kind(), ty::Ref(..))
            && matches!(p.kind, E::Path(hir::QPath::Resolved(_, path)) if matches!(path.res,Res::Local(_)))) {
            return (Projection, e.span);
        }
        let why = if matches!(base.kind, E::Unary(hir::UnOp::Deref, _))
            || self
                .types
                .expr_adjustments(base)
                .iter()
                .any(|a| matches!(a.kind, ty::adjustment::Adjust::Deref(_)))
        {
            FieldLimit::Through
        } else if matches!(
            base.kind,
            E::Call(..) | E::MethodCall(..) | E::Struct(..) | E::Tup(..)
        ) {
            FieldLimit::Temporary
        } else if !matches!(base.kind, E::Path(hir::QPath::Resolved(_,p)) if matches!(p.res, Res::Local(_)))
        {
            FieldLimit::Base
        } else {
            return (Projection, e.span);
        };
        (FieldUse(why), e.span)
    }

    fn destination(&mut self, e: &hir::Expr<'tcx>) -> Check<Target> {
        if matches!(e.kind, E::Unary(hir::UnOp::Deref, _)) {
            self.plain(e)?;
            let place = self.dereference(e, true)?;
            self.positions.require(e, Entry::Destination)?;
            self.charge(place.token);
            Ok(Target {
                place,
                path: TargetPath::Through(None),
            })
        } else if matches!(e.kind, E::Field(..)) {
            self.positions.require(e, Entry::Destination)?;
            let (place, field) = self.selection(e, FieldRole::Target)?;
            self.charge(place.token);
            let path = if self.bindings[place.slot].ty.is_reference() {
                TargetPath::Through(Some(field))
            } else {
                self.changes[place.slot]
                    .write(&self.bindings[place.slot].members, Some(field.index));
                TargetPath::Field(field)
            };
            Ok(Target { place, path })
        } else {
            let place = self.place(e)?;
            self.positions.require(e, Entry::Destination)?;
            self.changes[place.slot].write(&self.bindings[place.slot].members, None);
            Ok(Target::direct(place))
        }
    }

    fn local(&self, e: &hir::Expr<'tcx>) -> Check<Place> {
        if matches!(e.kind, E::Field(..)) {
            return Err(self.field_limit(e));
        }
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
        Ok(Place::named(slot, self.file.written(token)?))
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
        self.positions.require(f, Entry::Path)?;
        let E::Path(ref q) = f.kind else {
            return Err((Call, f.span));
        };
        let res = self.types.qpath_res(q, f.hir_id);
        if matches!(res, Res::SelfCtor(_)) {
            return self.construction(e, ungrouped);
        }
        let Res::Def(role, id) = res else {
            return Err((Call, f.span));
        };
        if matches!(role, DefKind::Ctor(_, hir::def::CtorKind::Fn)) {
            return self.construction(e, ungrouped);
        }
        let segment = match q {
            hir::QPath::Resolved(_, path) => path.segments.last().ok_or((MissingSource, f.span))?,
            hir::QPath::TypeRelative(_, segment) => *segment,
        };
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
        if role == DefKind::Fn && standard_drop(self.cx, q, id) {
            return Err((DropCall, f.span));
        }
        let (args, text) = match role {
            DefKind::Fn | DefKind::AssocFn if id.is_local() => {
                // The formal regions at a direct call are fresh. An explicit
                // lifetime argument could fix one in the caller instead.
                if segment.args().span_ext().is_some() && !segment.args().args.is_empty() {
                    return Err((Call, f.span));
                }
                // A projection in the qualifier can survive even a
                // type alias. It must have no parameters of its own
                // to instantiate when we check the annotation.
                if let Some(annotation) = self.types.user_provided_types().get(f.hir_id) {
                    if let ty::UserTypeKind::TypeOf(_, user) = annotation.value.kind {
                        if let Some(owner) = user.user_self_ty {
                            use ty::TypeVisitableExt;
                            let t = owner.self_ty;
                            if !t.is_global()
                                || t.has_bound_vars()
                                || t.has_free_regions()
                                || t.has_type_flags(ty::TypeFlags::HAS_CANONICAL_BOUND)
                            {
                                return Err((Type, f.span));
                            }
                        }
                    }
                }
                let local = id.as_local().ok_or((Call, f.span))?;
                return self.program_call(local, path, f.span, ty, None, args);
            }
            DefKind::AssocFn
                if self.on_str(id)
                    || (!id.is_local()
                        && self.cx.is_diagnostic_item(
                            rustc_span::Symbol::intern("string_as_str"),
                            id,
                        )) =>
            {
                let [receiver] = args else {
                    return Err((Call, f.span));
                };
                let ty::FnDef(def, params) = *self.types.expr_ty(f).kind() else {
                    return Err((Call, f.span));
                };
                if def != id || !params.is_empty() || segment.args().span_ext().is_some() {
                    return Err((Call, f.span));
                }
                if self.on_str(id) {
                    return self.str_call(path, id, ty, receiver);
                }
                return self.string_view(path, id, ty, receiver);
            }
            DefKind::AssocFn
                if !id.is_local()
                    && (self.cx.is_diagnostic_item(rustc_span::sym::box_new, id)
                        || super::vectors::is_new(self.cx, id)) =>
            {
                self.container(e, f, args, id)?;
                let values = args
                    .iter()
                    .map(|arg| self.expr(arg))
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
            selected: vec![],
            slice_of: None,
            range: None,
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
                    if stmt.span.from_expansion() && e.span.from_expansion() =>
                {
                    Invocation::read(self.cx, e.span)?.span()
                }
                _ => stmt.span,
            };
            source(self.cx, stmt.hir_id, here)?;
            let statement = ranges.next(stmt)?;
            let action = match stmt.kind {
                S::Let(l)
                    if l.els.is_none()
                        && l.super_.is_none()
                        && matches!(l.source, hir::LocalSource::Normal)
                        && !matches!(
                            l.pat.kind,
                            P::Binding(hir::BindingMode(hir::ByRef::No, _), _, _, None)
                        ) =>
                {
                    Action::Unpack(self.unpack(l, stmt.span, site)?)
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
                    let value = l.init.map(|e| self.expr(e)).transpose()?;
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
                    if let Some(e) = &value {
                        self.suppliers[slot] = self.supplier(e);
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
                    // A temporary in this one position dies at the
                    // semicolon. Never pass that date to a nested call.
                    let value = self.expr_in(e, Some(Use::MethodStatement(statement)))?;
                    if value.ty.is_reference() {
                        let mut leaf = &value;
                        while let Form::Block(frame) = &leaf.form {
                            leaf = frame.tail.as_ref().ok_or((Type, e.span))?;
                        }
                        // A loan needs a binding or an argument. A discarded
                        // copy is still a read, even with no new carrier.
                        // A discarded &v[i] also creates a private &*result
                        // after the call. There is no receiver for that loan.
                        if matches!(
                            leaf.form,
                            Form::Borrow { .. } | Form::Share { .. } | Form::Slice(_)
                        ) || matches!(leaf.form, Form::Call { path, .. }
                        if self.file.snippet(path).starts_with('['))
                        {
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
                            Form::Choose { .. } | Form::Arm { .. } | Form::Block(_)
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
                    self.positions.require(e, Entry::Terminal)?;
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
            let value = self.expr_in(operand, Some(usage))?;
            if outer
                && matches!(value.ty, Kind::Shared(_))
                && self.bindings[..self.parameters]
                    .iter()
                    .any(|b| b.ty.is_mutable_reference())
                && (!statements.is_empty() || !self.returned_view(operand, &value))
            {
                return Err((Type, operand.span));
            }
            (Some(value), Some(enclosure))
        } else {
            (None, None)
        };
        for s in statements.iter().rev() {
            match &s.action {
                Action::Let { slot, .. } => self.deactivate(*slot),
                Action::Unpack(plan) => {
                    for b in &plan.bindings {
                        self.deactivate(b.slot)
                    }
                }
                Action::Evaluate(_) => {}
            }
        }
        let scope = Scope {
            block: site,
            statements,
            tail,
            outgoing: None,
            enclosure,
        };
        let items = scope
            .statements
            .iter()
            .map(|s| s.site)
            .chain(scope.tail_extent());
        let extra = items
            .clone()
            .zip(items.skip(1))
            .filter(|(a, b)| a.last == b.first)
            .count();
        self.inline = self.inline.saturating_add(extra);
        Ok(scope)
    }

    fn deactivate(&mut self, slot: Slot) {
        self.visible
            .get_mut(&self.bindings[slot].name)
            .unwrap()
            .pop();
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
                let arg = self.expr(arg)?;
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
            let value = Box::new(self.expr(right)?);
            // The implicit target read is here, after the RHS.
            // Only inputs of this update finish before its own write.
            self.finish(base)?;
            let target = self.destination(left)?;
            Ok(Form::Update { target, op, value })
        } else {
            Ok(Form::Calculate {
                op,
                args: vec![self.expr(left)?, self.expr(right)?],
            })
        }
    }

    fn expr(&mut self, e: &hir::Expr<'tcx>) -> Check<Expr> {
        self.expr_in(e, None)
    }

    // The caller supplies only information which is not on the
    // edge itself: the enclosing consumer of a tail, a semicolon's
    // extent, or resolution as a constructor.
    fn expr_in(&mut self, e: &hir::Expr<'tcx>, enclosing: Option<Use>) -> Check<Expr> {
        use super::roles::Input as I;
        let base = self.pending.len();
        let entry = self.positions.entry(e)?;
        let usage = match entry {
            Entry::Value(I::Finish | I::Subject) | Entry::Condition => Use::Finish,
            Entry::Value(I::Argument) | Entry::Receiver => Use::Argument,
            Entry::Value(I::Call) => enclosing.unwrap_or(Use::Argument),
            Entry::Value(I::Statement | I::Tail) => enclosing.ok_or((MissingSource, e.span))?,
            Entry::Value(I::Field) => Use::Field,
            Entry::Value(I::Return) => Use::Return,
            Entry::Value(I::Calculation) => Use::Arithmetic,
            Entry::Value(I::Element) => Use::Element,
            // A borrowed temporary in push_str is evaluated before the borrow.
            Entry::Address => Use::Argument,
            // The block reader has already taken any terminal return.
            Entry::Terminal => enclosing.unwrap_or(Use::Finish),
            Entry::Exclude(why) => return Err((why, e.span)),
            Entry::Path | Entry::Prefix | Entry::Destination | Entry::Body | Entry::Range => {
                return Err((MissingSource, e.span));
            }
        };
        if e.span.from_expansion() {
            return match Invocation::read(self.cx, e.span)? {
                Invocation::Format(inv) => {
                    let value = self.format(e, inv)?;
                    // Formatting can hold the operands of one calculation
                    // across every later argument. Check them at the sink.
                    self.finish(base)?;
                    Ok(value)
                }
                Invocation::Vector(inv) => self.vector(e, inv),
            };
        }
        let ty = kind(
            self.cx,
            self.file,
            self.types.hir_owner.def_id,
            self.types.expr_ty(e),
            e.span,
        )?;
        if matches!(e.kind, E::Struct(_, _, hir::StructTailExpr::Base(_))) {
            return Err((FieldUse(FieldLimit::Update), e.span));
        }
        let enclosing =
            ty.is_reference() && matches!(e.kind, E::If(..) | E::Match(..) | E::Block(_, None));
        let slice = self.string_slice(e);
        let index = matches!(e.kind, E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, p)
            if matches!(p.kind, E::Index(..)));
        // A direct call may supply a binding or end at a semicolon.
        // In either case check the call itself without an adjustment.
        let operation = Application::read(self.types, e);
        let result_here =
            usage == Use::Finish && matches!(operation, Some(Application::Function(..)));
        if (ty.is_mutable_reference() && !result_here && !enclosing)
            || (!slice && !index && matches!(e.kind, E::AddrOf(hir::BorrowKind::Ref, ..)))
        {
            return self.reference(e, ty);
        }
        // A slice on a block still delays delivery until the
        // closing brace. Only its supplier moves to the tail.
        let outgoing = if enclosing && slice {
            Some(Outgoing::Shared)
        } else if enclosing && !self.types.expr_adjustments(e).is_empty() {
            Some(self.outgoing(e, &ty)?)
        } else {
            None
        };
        let site = if slice || outgoing.is_some() {
            source(self.cx, e.hir_id, e.span)?;
            self.file.written(e.span)?
        } else {
            self.plain(e)?
        };
        let ungrouped = match e.kind {
            E::AddrOf(_, _, place) if index => self.file.ungrouped(place)?,
            _ => self.file.ungrouped(e)?,
        };
        let mut form = match e.kind {
            // A bare unit Self can disappear into an operand.
            // Require a materialized value for this spelling.
            E::Path(ref q)
                if !matches!(usage, Use::Finish | Use::Return)
                    && matches!(self.types.qpath_res(q, e.hir_id), Res::SelfCtor(_)) =>
            {
                return Err((Expression, e.span))
            }
            E::Path(ref q)
                if matches!(
                    self.types.qpath_res(q, e.hir_id),
                    Res::Def(DefKind::Ctor(_, hir::def::CtorKind::Const), _) | Res::SelfCtor(_)
                ) =>
            {
                self.construction(e, ungrouped)?
            }
            E::Field(..) | E::Path(_) => {
                let (place, field) = if matches!(e.kind, E::Field(..)) {
                    let (owner, field) = self.selection(e, FieldRole::Value)?;
                    (owner, Some(field))
                } else {
                    (self.local(e)?, None)
                };
                if field.is_some() && self.bindings[place.slot].ty.is_reference() {
                    if ty.moves() || ty.is_reference() {
                        return Err((Projection, e.span));
                    }
                    self.charge(place.token);
                    Form::Load {
                        source: place,
                        field,
                    }
                } else {
                    if usage == Use::Arithmetic {
                        if field.is_some() || self.exposed.contains(&place.slot) {
                            self.charge(place.token);
                        }
                        let subject = place.subject(field.as_ref());
                        self.pending.push((
                            subject,
                            self.changes[place.slot].at(subject.field),
                            e.span,
                        ));
                    } else {
                        self.charge(place.token);
                    }
                    Form::Read {
                        source: place,
                        field,
                    }
                }
            }
            E::Index(..) if usage == Use::Element => self.subscript(e)?,
            E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, place) if index => {
                self.positions.require(place, Entry::Address)?;
                self.subscript(place)?
            }
            E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, place) if slice => {
                // The outer conversion keeps the address of the String
                // as its input. It may have selected just one field.
                self.address(place, BorrowKind::Shared, &ty, None)?
            }
            // The consumer checks the type of a pattern subject.
            // In particular a tag inspection can use a non-Copy enum.
            E::Unary(hir::UnOp::Deref, _)
                if !ty.is_reference() && (!ty.moves() || entry == Entry::Value(I::Subject)) =>
            {
                let place = self.dereference(e, false)?;
                self.charge(place.token);
                Form::Load {
                    source: place,
                    field: None,
                }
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
                let value = Box::new(self.expr(right)?);
                let target = self.destination(left)?;
                if matches!(target.path, TargetPath::Binding) {
                    let slot = target.place.slot;
                    self.suppliers[slot] = self.supplier(&value);
                    if self.bindings[slot].ty.is_mutable_reference() {
                        self.reassigned.insert(slot, (site, e.span));
                    }
                }
                let rhs = self
                    .file
                    .right_operand(ungrouped, value.site)
                    .ok_or((MissingSource, right.span))?;
                Form::Assign { value, target, rhs }
            }

            E::Block(b, None) => Form::Block(Box::new(self.block(b, false, usage)?)),
            E::Block(..) => return Err((Block, e.span)),
            E::If(test, yes, no) => self.conditional(e.span, ungrouped, test, yes, no)?,
            E::Match(test, arms, hir::MatchSource::Normal) => {
                self.matching(e.span, ungrouped, test, arms)?
            }
            E::Match(_, _, hir::MatchSource::Postfix) => return Err((Match, e.span)),
            E::Match(..) | E::Loop(..) | E::Break(..) | E::Continue(..) | E::Ret(..) => {
                return Err((Branch, e.span))
            }
            E::Call(..) | E::MethodCall(..) => match operation {
                Some(Application::Function(f, args)) => {
                    self.call(e, f, args, ty.clone(), ungrouped)?
                }
                Some(Application::Method(..)) => {
                    let call = self.method(e, ty.clone(), usage)?;
                    if let Form::Call { path, .. } = &call {
                        self.dot_calls.insert(path.start);
                    }
                    call
                }
                Some(Application::Index { .. }) | None => return Err((Expression, e.span)),
            },
            E::ConstBlock(_)
            | E::Array(_)
            | E::Use(..)
            | E::Unary(..)
            | E::Cast(..)
            | E::Type(..)
            | E::DropTemps(_)
            | E::Let(_)
            | E::Closure(_)
            | E::Index(..)
            | E::AddrOf(..)
            | E::Become(_)
            | E::InlineAsm(_)
            | E::OffsetOf(..)
            | E::Struct(..)
            | E::Repeat(..)
            | E::Yield(..)
            | E::UnsafeBinderCast(..)
            | E::Err(_) => return Err((Expression, e.span)),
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
        if let Form::Call { args, selected, .. } = &form {
            if ty.is_mutable_reference() {
                // Each selected input supplies a fresh loan of a local.
                // The call can require them all without choosing a
                // named target for a write through the result.
                if selected.is_empty()
                    || selected.iter().any(|&i| {
                        !matches!(&args[i].form, Form::Borrow { access, .. }
                        if access.kind == BorrowKind::Mutable && !access.through)
                    })
                {
                    return Err((MutableSupplier, e.span));
                }
            } else if selected.iter().any(|&i| !self.shared_input(&args[i])) {
                return Err((MutableSupplier, e.span));
            }
            // An index checks its own inputs, including when used
            // directly as the receiver of a string operation.
            if matches!(e.kind, E::Call(..) | E::MethodCall(..)) {
                self.stable_inputs(args, site.end)?;
            }
            for arg in args {
                if let Form::Borrow {
                    source,
                    field,
                    access,
                    forward,
                } = &arg.form
                {
                    if !access.through
                        && forward.as_ref().map_or(access.kind, |f| f.kind) != BorrowKind::Shared
                    {
                        self.changes[source.slot].write(
                            &self.bindings[source.slot].members,
                            field.as_ref().map(|f| f.index),
                        );
                    }
                }
            }
        }
        // A whole result has a transfer even when forwarded to another
        // call. A scalar result may have no intervening sign at all.
        if matches!(
            usage,
            Use::Return | Use::Finish | Use::Field | Use::MethodStatement(_) | Use::Element
        ) || ty.marked_result()
            || (ty.is_reference() && matches!(form, Form::Call { .. }))
        {
            self.finish(base)?;
        }
        if usage == Use::Element {
            let Kind::Value(ground) = &ty else {
                return Err((Projection, e.span));
            };
            if ty.marked_result() || ty == Kind::UNIT {
                return Err((Projection, e.span));
            }
            let call = Expr {
                site,
                ungrouped,
                ty: Kind::Shared(ground.clone()),
                form,
            };
            return Ok(Expr {
                site,
                ungrouped,
                ty,
                form: Form::Element(Box::new(call)),
            });
        }
        let value = Expr {
            site,
            ungrouped,
            ty,
            form,
        };
        if slice {
            value.into_slice(e.span)
        } else {
            Ok(value)
        }
    }
}

#[cfg(test)]
pub(super) fn read(tcx: TyCtxt<'_>, file: &File, def: LocalDefId) -> Check<Function> {
    let positions = super::roles::Positions::read(tcx.hir_body_owned_by(def));
    at_positions(tcx, file, def, &positions)
}

pub(super) fn at_positions(
    tcx: TyCtxt<'_>,
    file: &File,
    def: LocalDefId,
    positions: &super::roles::Positions,
) -> Check<Function> {
    let mut bangs = BTreeSet::new();
    let (result, interface) = signature(tcx, file, def, Some(&mut bangs))?;
    let body = tcx.hir_body_owned_by(def);
    if let ControlFlow::Break(at) = WrittenTypes::new(tcx).visit_body(body) {
        return Err((Type, at));
    }
    let mut r = Reader {
        positions,
        parameters: body.params.len(),
        interfaces: Interfaces::from([(def.local_def_index.as_u32(), interface)]),
        dot_calls: BTreeSet::new(),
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
        inline: 0,
        changes: vec![],
        suppliers: vec![],
        reassigned: HashMap::new(),
        exposed: BTreeSet::new(),
        pending: vec![],
    };
    let e = body.value;
    source(tcx, e.hir_id, e.span)?;
    positions.require(e, Entry::Body)?;
    let E::Block(block, None) = e.kind else {
        return Err((Block, e.span));
    };
    let site = file.written(block.span)?;
    for param in body.params {
        let slot = r.bind(param.pat, param.span, site)?;
        if r.bindings[slot].ty.is_mutable_reference() {
            r.suppliers[slot] = Supplier::ThroughMutable;
        }
        r.activate(slot);
        r.charge(r.bindings[slot].token);
    }
    let mut scope = r.block(block, true, Use::Return)?;
    if !r.bangs.is_empty() {
        return Err((Expansion, block.span));
    }
    // A visit carries one parameter's reborrow all the way out.
    if result.is_mutable_reference() {
        if !scope.statements.is_empty()
            || scope.return_end().is_some()
            || r.bindings[..body.params.len()]
                .iter()
                .any(|b| b.ty.needs_drop())
            || !scope
                .tail
                .as_ref()
                .is_some_and(|e| e.parameter_reborrow(&r.bindings[..body.params.len()]))
            || r.autoref(e)?.1 != BorrowKind::Mutable
        {
            return Err((Adjustment, block.span));
        }
        scope.outgoing = Some(Outgoing::Reborrow(Forwarding {
            kind: BorrowKind::Mutable,
            storage: Some(file.written(tcx.sess.source_map().end_point(block.span))?),
        }));
    }
    use ty::adjustment::{Adjust, Adjustment as Coercion};
    // A final return can make the block diverge or can itself be
    // the coerced expression. Neither adjustment supplies a value.
    let boundary = |node: &hir::Expr<'_>| match r.types.expr_adjustments(node) {
        [] => Ok(()),
        [Coercion {
            kind: Adjust::NeverToAny,
            target,
        }] if scope.return_end().is_some()
            && r.types.expr_ty(node).is_never()
            && kind(tcx, file, def, *target, node.span)? == result =>
        {
            Ok(())
        }
        _ => Err((Adjustment, node.span)),
    };
    if scope.outgoing.is_none() {
        boundary(e)?;
    }
    if scope.return_end().is_some() {
        if let Some(node) = block.expr {
            if !r.types.expr_ty(node).is_never() {
                return Err((Type, node.span));
            }
            boundary(node)?;
        }
    }
    if scope.tail.as_ref().is_some_and(|e| e.ty != result) {
        return Err((Type, block.span));
    }
    let ways = if r.branching {
        branches::check(&scope, block)?
    } else {
        1
    };
    let busiest = r
        .transfers
        .into_iter()
        .max_by_key(|&(line, n)| (n, std::cmp::Reverse(line)));
    let mut by_name: BTreeMap<(bool, String), Vec<usize>> = BTreeMap::new();
    for (i, var) in r.bindings.iter().enumerate() {
        let owned = var.result_subject();
        let label = if owned { &var.spelling } else { &var.name };
        by_name.entry((owned, label.clone())).or_default().push(i);
    }
    // A result heading already identifies its expression unless
    // several shorten to the same spelling.
    for mut slots in by_name.into_values() {
        slots.sort_by_key(|&i| r.bindings[i].token.start);
        if slots.len() == 1 && !r.bindings[slots[0]].test_address() {
            continue;
        }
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
        interfaces: r.interfaces,
        dot_calls: r.dot_calls,
        body: scope,
        discards: r.discards,
        in_comment,
        result,
        parameters: body.params.len(),
        bindings: r.bindings,
        busiest,
        inline: r.inline,
    })
}
