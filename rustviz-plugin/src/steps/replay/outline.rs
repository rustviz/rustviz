//! The normal path comes from MIR. To place its operations in the
//! source we also need the ends of expressions, the lexical intervals
//! of declarations and statement boundaries that emit no instruction.
//! All points are byte boundaries. A display row alone cannot order
//! a receipt, inner drops and a later operation on that same row.
use super::{Check, Error, Target};
use crate::steps::{
    file::{File, Site},
    history::{Arm, BorrowKind, Fork, Label, Selector},
    lowered,
    paths::Choice,
    written::{Place, Slot, TargetPath},
    Kind,
};
use rustc_hir::{
    self as hir,
    def::Res,
    def_id::{DefId, LocalDefId},
    intravisit::{self, Visitor},
    ExprKind as E, StmtKind as S,
};
use rustc_middle::{
    mir::{Body, Local, VarDebugInfoContents},
    ty::TyCtxt,
};
use rustc_span::{BytePos, Span};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
};

pub(super) struct Var {
    pub subject: Option<Site>,
    pub name: String,
    pub token: Site,
    pub kind: Kind,
    pub members: Vec<crate::steps::history::Member>,
    pub mutable: bool,
    pub declared: Site,
    pub scope: Site,
    pub entered: bool,
    pub arm: bool,
    pub uninitialized: bool,
    pub local: Local,
}

impl Var {
    pub fn owned(&self) -> &[crate::steps::history::Member] {
        match self.kind {
            Kind::Value(_) => &self.members,
            Kind::Shared(_) | Kind::Mutable(_) => &[],
        }
    }
}
pub(super) struct Between {
    pub left: Option<Site>,
    pub start: usize,
    pub row: usize,
    pub next: Site,
}

pub(super) struct Receipt {
    pub point: usize,
    pub brace: Option<Site>,
    pub arm_value: Option<Site>,
    /// From the last transfer back to the supplier.
    pub transfers: Vec<Transfer>,
}

impl Receipt {
    pub fn delay(&self) -> Option<Site> {
        self.brace.filter(|_| !self.transfers.is_empty())
    }
}

pub(super) struct Store {
    pub rhs: Site,
    pub target: Target,
    pub receipt: Receipt,
}

pub(super) enum Transfer {
    Move(Site),
    Slice,
    Reborrow(BorrowKind),
}

pub(super) enum Receiver {
    Assignment(Target),
    Argument { call: Site, index: usize },
}

pub(super) struct Stage {
    pub receiver: Receiver,
    pub choice: Site,
    pub supply: Receipt,
    pub consume: rustc_middle::mir::Location,
}

pub(super) struct Call {
    pub sites: Vec<Site>,
    // A format expansion has its own checked sequence of calls.
    // An ordinary call selects a single function or method.
    pub definition: Option<DefId>,
    pub finish: usize,
    pub point: usize,
    pub wait: usize,
}

pub(super) struct Calculation {
    pub site: Site,
    pub target: Option<Target>,
    pub finish: usize,
}

pub(super) struct Mention {
    pub slot: Slot,
    pub subject: Site,
    pub pattern: Site,
}

// A pattern span on an instruction identifies the new name. The
// mention identifies the source. Neither says which fields were read.
#[derive(Clone, Copy)]
pub(super) struct Binding {
    pub at: Site,
    pub dest: Place,
    pub rhs: Site,
    pub base: Place,
}

impl Binding {
    pub fn store(self) -> Store {
        Store {
            target: Target::direct(self.dest),
            rhs: self.base.arrival.unwrap_or(self.rhs),
            receipt: Receipt {
                transfers: vec![],
                // Each implicit projection precedes any enclosing
                // parentheses, even the first of many installations.
                point: self.base.date().end,
                brace: None,
                arm_value: None,
            },
        }
    }
}

#[derive(Default)]
struct Names<'tcx>(Vec<&'tcx hir::Pat<'tcx>>);
impl<'tcx> Visitor<'tcx> for Names<'tcx> {
    fn visit_pat(&mut self, p: &'tcx hir::Pat<'tcx>) {
        if matches!(p.kind, hir::PatKind::Binding(..)) {
            self.0.push(p)
        }
        intravisit::walk_pat(self, p)
    }
}

pub(super) struct Outline {
    pub patterns: HashMap<Local, Binding>,
    pub subjects: BTreeMap<usize, (Site, Local)>,
    pub tests: VecDeque<(Choice, Fork)>,
    pub mentions: VecDeque<Mention>,
    pub block: Site,
    pub blocks: Vec<(Site, Vec<Site>)>,
    pub frames: Vec<Site>,
    pub intervals: Vec<Between>,
    pub tail: Option<Receipt>,
    pub vars: Vec<Var>,
    slot: Vec<Option<Slot>>,
    pub builds: VecDeque<super::construction::SiteOfBuild>,
    pub stores: VecDeque<Store>,
    pub stages: BTreeMap<Local, Stage>,
    pub borrows: VecDeque<Place>,
    // Base token to its place and the end of the operand of '*'.
    pub loads: BTreeMap<usize, (Place, Site)>,
    pub calculations: VecDeque<Calculation>,
    pub calls: BTreeMap<usize, Call>,
    pub discards: VecDeque<Site>,
    /// Match expression start to full compiled statement.
    pub match_statements: BTreeMap<usize, Site>,
    /// End of an optional semicolon to the already complete statement.
    detached: BTreeMap<usize, Site>,
}

pub(super) fn site(file: &File, span: Span) -> Check<Site> {
    // The raw bounds in HIR and MIR are evidence. No expression
    // shortening or extension by the written reader applies here.
    if span.from_expansion() {
        return Err(Error::Source);
    }
    file.original_site(span).ok_or(Error::Source)
}

pub(super) fn storage_end(
    file: &File,
    formats: &crate::steps::formatting::instructions::Program,
    body: &Body<'_>,
    loc: rustc_middle::mir::Location,
) -> Check<crate::steps::Site> {
    let span = body.source_info(loc).span;
    if span.from_expansion() && formats.support.contains(&loc) {
        // The format walk identified the private reference
        // and required this expansion's sink before its death.
        // Use the closing delimiter for this hidden boundary.
        let invocation = site(file, span.source_callsite())?;
        let last = invocation.end.checked_sub(1).ok_or(Error::Source)?;
        return file.range(last, invocation.end).ok_or(Error::Source);
    }
    site(file, span)
}

pub(super) fn token(file: &File, span: Span, path: bool) -> Check<Site> {
    file.token(span, path).map_err(|_| Error::Source)
}

// A free call's HIR span can include grouping. Begin after
// the entire callee expression, including any grouping around it.
// Read one argument list in the compiler's original source.
fn free_call_end(file: &File, call: Span, callee: Span) -> Check<usize> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let suffix = call.with_lo(callee.hi());
    let text = file
        .original_text(site(file, suffix)?)
        .ok_or(Error::Source)?;
    let mut depth = 0usize;
    let mut at = suffix.lo();
    for t in tokenize(text, FrontmatterAllowed::No) {
        at = at + BytePos(t.len);
        match t.kind {
            K::OpenParen => depth += 1,
            K::CloseParen if depth == 1 => return Ok(site(file, suffix.with_hi(at))?.last),
            K::Whitespace | K::BlockComment { .. } | K::LineComment { .. } => (),
            _ if depth == 0 => return Err(Error::Source),
            K::CloseParen => depth -= 1,
            _ => (),
        }
    }
    Err(Error::Source)
}

// A conditional and a match both end with a brace. Strip
// grouping at the *right*, using the compiler's original bytes.
// Neither comments nor strings can end a block.
fn choice_end(file: &File, span: Span) -> Check<usize> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let source = file.original_text(site(file, span)?).ok_or(Error::Source)?;
    let mut at = span.lo();
    let mut last = None;
    for token in tokenize(source, FrontmatterAllowed::No) {
        at = at + BytePos(token.len);
        match token.kind {
            K::CloseBrace => last = Some(at),
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } | K::CloseParen => (),
            _ => last = None,
        }
    }
    Ok(site(file, span.with_hi(last.ok_or(Error::Source)?))?.last)
}

#[derive(Default)]
struct Syntax<'tcx> {
    branches: Vec<&'tcx hir::Expr<'tcx>>,
    blocks: Vec<&'tcx hir::Block<'tcx>>,
    assignments: Vec<&'tcx hir::Expr<'tcx>>,
    addresses: Vec<&'tcx hir::Expr<'tcx>>,
    stars: Vec<&'tcx hir::Expr<'tcx>>,
    calculations: Vec<(&'tcx hir::Expr<'tcx>, &'tcx hir::Expr<'tcx>)>,
    calls: Vec<&'tcx hir::Expr<'tcx>>,
    potential: Vec<&'tcx hir::Expr<'tcx>>,
}

impl<'tcx> Visitor<'tcx> for Syntax<'tcx> {
    fn visit_block(&mut self, b: &'tcx hir::Block<'tcx>) {
        self.blocks.push(b);
        intravisit::walk_block(self, b);
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        // The generated bindings belong to the instruction reader.
        // Keep the invocation and its original call operands.
        if e.span.from_expansion() {
            self.calls.push(e);
            crate::steps::expansion::visit_written_calls(e, self);
            return;
        }
        match e.kind {
            E::If(..) | E::Match(_, _, hir::MatchSource::Normal) => self.branches.push(e),
            // A star inside a selection belongs to the projection,
            // never to a separate value load.
            E::Field(base, _) if matches!(base.kind, E::Unary(hir::UnOp::Deref, _)) => {
                intravisit::walk_expr(self, base);
                return;
            }
            E::Unary(hir::UnOp::Deref, _) => {
                self.stars.push(e);
            }
            E::Assign(..) => self.assignments.push(e),
            E::AddrOf(_, _, p) if matches!(p.kind, E::Index(..)) => {}
            E::Index(base, key, _) => {
                self.addresses.push(base);
                self.calls.push(e);
                if let E::Struct(_, fields, _) = key.kind {
                    self.visit_expr(base);
                    for field in fields {
                        self.visit_expr(field.expr);
                    }
                    return;
                }
            }
            E::AddrOf(_, _, p) => self.addresses.push(p),
            E::AssignOp(_, _, rhs) => {
                self.assignments.push(e);
                self.calculations.push((e, rhs));
            }
            E::Binary(_, _, rhs) => self.calculations.push((e, rhs)),
            E::Unary(hir::UnOp::Neg, arg) if !matches!(arg.kind, E::Lit(_)) => {
                self.calculations.push((e, arg))
            }
            E::Tup([_, ..]) | E::Struct(..) | E::Path(..) => self.potential.push(e),
            E::Call(..) | E::MethodCall(..) => self.calls.push(e),
            _ => {}
        }
        intravisit::walk_expr(self, e);
    }
    // Type arguments can contain other bodies. Only index expressions
    // of this function, never operands or declarations in type syntax.
    fn visit_ty(&mut self, _: &'tcx hir::Ty<'tcx, hir::AmbigArg>) {}
    fn visit_path(&mut self, _: &hir::Path<'tcx>, _: hir::HirId) {}
}

/// Bind compiler choices to HIR occurrences independently of the
/// source interpreter. Keep the complete declaration inventory even
/// for arms that have no instructions on this particular visit.
#[derive(Default)]
struct Route<'tcx> {
    tests: VecDeque<(Choice, Fork)>,
    mentions: Vec<(hir::HirId, Site, Site)>,
    selected: HashMap<hir::HirId, Option<&'tcx hir::Expr<'tcx>>>,
    skipped: Vec<Span>,
}

impl<'tcx> Route<'tcx> {
    fn entered(&self, at: Span) -> bool {
        !self
            .skipped
            .iter()
            .any(|s| s.contains(at.source_callsite()))
    }

    // A scalar table entry alone can't distinguish a literal
    // from a constant path with the same value. Check the form
    // against the recovered case, including the constructor ID
    // when a named path is allowed.
    fn candidate(file: &File, p: &hir::Pat<'tcx>) -> Check<Site> {
        let span = match p.kind {
            hir::PatKind::Binding(_, _, ident, _) => p.span.with_hi(ident.span.hi()),
            _ => p.span,
        };
        site(file, span)
    }

    fn fallback(mut p: &hir::Pat<'tcx>) -> bool {
        while let hir::PatKind::Binding(_, _, _, Some(q))
        | hir::PatKind::Ref(q, hir::Pinnedness::Not, _) = p.kind
        {
            p = q;
        }
        matches!(
            p.kind,
            hir::PatKind::Wild | hir::PatKind::Binding(_, _, _, None)
        )
    }
    fn pattern(
        tcx: TyCtxt<'tcx>,
        file: &File,
        bound_span: Option<Site>,
        types: &rustc_middle::ty::TypeckResults<'tcx>,
        p: &hir::Pat<'tcx>,
        selector: Selector,
    ) -> Check<()> {
        use rustc_hir::def::{CtorKind, CtorOf, DefKind};
        if let hir::PatKind::TupleStruct(ref path, ..) | hir::PatKind::Struct(ref path, ..) = p.kind
        {
            let Selector::Variant(i) = selector else {
                return Err(Error::Choices);
            };
            let def = types
                .pat_ty(p)
                .ty_adt_def()
                .filter(|d| d.is_enum())
                .ok_or(Error::Choices)?;
            let v = def.variants().raw.get(i).ok_or(Error::Choices)?;
            match types.qpath_res(path, p.hir_id) {
                Res::Def(DefKind::Ctor(CtorOf::Variant, _), id) if v.ctor_def_id() == Some(id) => {
                    ()
                }
                Res::Def(DefKind::Variant, id) if v.def_id == id => (),
                _ => return Err(Error::Choices),
            }
            let mut flat = true;
            p.walk_always(|child| {
                use hir::PatKind::*;
                flat &= match child.kind {
                    Binding(..) | Wild | Tuple(..) => true,
                    TupleStruct(..) | Struct(..) => {
                        child.hir_id == p.hir_id
                            || types
                                .pat_ty(child)
                                .ty_adt_def()
                                .is_some_and(|d| d.is_struct())
                    }
                    _ => false,
                }
            });
            return flat.then_some(()).ok_or(Error::Choices);
        }
        use rustc_middle::ty;
        let ty = types.pat_ty(p);
        let read = |q: &hir::PatExpr<'tcx>| {
            let hir::PatExprKind::Lit { lit, negated } = q.kind else {
                return Err(Error::Choices);
            };
            let env = ty::TypingEnv::non_body_analysis(tcx, types.hir_owner.def_id);
            tcx.at(q.span)
                .lit_to_const(ty::LitToConstInput {
                    lit: lit.node,
                    neg: negated,
                    ty: Some(ty),
                })
                .and_then(|n| n.try_to_bits(tcx, env))
                .ok_or(Error::Choices)
        };
        if let hir::PatKind::Range(a, b, end) = p.kind {
            let a = a.map(read).transpose()?;
            let b = b.map(read).transpose()?;
            let closed = end == hir::RangeEnd::Included;
            return match selector {
                Selector::Range {
                    low,
                    high,
                    inclusive,
                } if bound_span == Some(site(file, p.span)?)
                    && a == low.map(|x| x.0)
                    && b == high.map(|x| x.0)
                    && inclusive == closed
                    && !(a == b && closed) =>
                {
                    Ok(())
                }
                Selector::Bits(x) if bound_span.is_none() && closed && a == Some(x) && b == a => {
                    Ok(())
                }
                _ => Err(Error::Choices),
            };
        }
        let hir::PatKind::Expr(e) = p.kind else {
            return if Self::fallback(p) && selector == Selector::Rest {
                Ok(())
            } else {
                Err(Error::Choices)
            };
        };
        match (e.kind, selector) {
            (hir::PatExprKind::Lit { .. }, Selector::Bits(bits)) if read(e)? == bits => Ok(()),
            (hir::PatExprKind::Path(path), Selector::Variant(i)) => {
                let Res::Def(DefKind::Ctor(CtorOf::Variant, CtorKind::Const), id) =
                    types.qpath_res(&path, e.hir_id)
                else {
                    return Err(Error::Choices);
                };
                let rustc_middle::ty::Adt(adt, _) = *types.node_type(p.hir_id).kind() else {
                    return Err(Error::Choices);
                };
                if !adt.is_enum()
                    || !adt
                        .variants()
                        .iter()
                        .nth(i)
                        .is_some_and(|v| v.ctor_def_id() == Some(id) && v.fields.is_empty())
                {
                    return Err(Error::Choices);
                }
                Ok(())
            }
            _ => Err(Error::Choices),
        }
    }

    fn read(
        tcx: TyCtxt<'tcx>,
        file: &File,
        types: &rustc_middle::ty::TypeckResults<'tcx>,
        syntax: &mut Syntax<'tcx>,
        via: &[Choice],
        program: &lowered::Program,
    ) -> Check<Self> {
        let mut route = Self::default();
        let mut choices = via.iter();
        for e in &syntax.branches {
            if !route.entered(e.span) {
                continue;
            }
            // One candidate with no test has no switch. Recover the
            // binding independently, then require a PlaceMention of
            // precisely that local on this path, in written order.
            if let E::Match(input, [arm], hir::MatchSource::Normal) = e.kind {
                let E::Path(ref q) = input.kind else {
                    return Err(Error::Choices);
                };
                let Res::Local(id) = types.qpath_res(q, input.hir_id) else {
                    return Err(Error::Binding);
                };
                if arm.guard.is_some() || !types.expr_adjustments(input).is_empty() {
                    return Err(Error::Choices);
                }
                let mut names = Names::default();
                names.visit_pat(arm.pat);
                if names.0.is_empty() {
                    if !matches!(arm.pat.kind, hir::PatKind::Wild)
                        || !types.expr_ty(e).is_unit()
                        || !types.expr_ty(arm.body).is_unit()
                    {
                        return Err(Error::Choices);
                    }
                    route
                        .mentions
                        .push((id, site(file, input.span)?, site(file, arm.pat.span)?));
                }
                route.selected.insert(e.hir_id, Some(arm.body));
                continue;
            }
            let &c = choices.next().ok_or(Error::Choices)?;
            let mut matching = program.switches.values().filter(|s| s.test == c.test);
            let switch = matching.next().ok_or(Error::Choices)?;
            if matching.next().is_some() {
                return Err(Error::Choices);
            }
            // Resolve each written leaf against the effective
            // keys of this particular entry, using every key once.
            // At a comparison chain check which of them can
            // actually be the target of the previous imaginary edge.
            let check = |i, p: &'tcx hir::Pat<'tcx>, selector| {
                use hir::PatKind as P;
                let table = switch.matching.as_ref().ok_or(Error::Choices)?;
                let options = table.options(i).ok_or(Error::Choices)?;
                if (selector == Selector::Or) != (!options.is_empty()) {
                    return Err(Error::Choices);
                }
                let mut remaining = if options.is_empty() {
                    vec![selector]
                } else {
                    options.to_vec()
                };
                let mut stack = vec![p];
                let mut first = true;
                while let Some(mut q) = stack.pop() {
                    while let P::Binding(_, _, _, Some(inner))
                    | P::Ref(inner, hir::Pinnedness::Not, _) = q.kind
                    {
                        q = inner;
                    }
                    if let P::Or(parts) = q.kind {
                        if !q.walk_short(|x| !matches!(x.kind, P::Binding(..))) {
                            return Err(Error::Choices);
                        }
                        stack.extend(parts.iter().rev());
                        continue;
                    }
                    let mut hit = None;
                    for (k, &key) in remaining.iter().enumerate() {
                        let site = switch
                            .series
                            .as_ref()
                            .and_then(|s| s.bounds.get(&key))
                            .copied();
                        if Self::pattern(tcx, file, site, types, q, key).is_ok() {
                            if hit.replace(k).is_some() {
                                return Err(Error::Choices);
                            }
                        }
                    }
                    let key = remaining.remove(hit.ok_or(Error::Choices)?);
                    if first && !table.starts(i, key) {
                        return Err(Error::Choices);
                    }
                    first = false;
                }
                if !remaining.is_empty() {
                    return Err(Error::Choices);
                }
                Ok(())
            };
            let mut alternatives = vec![];
            let subject = match (e.kind, &switch.matching) {
                (E::If(cond, yes, no), table) => {
                    let (label, input) = match (cond.kind, table) {
                        (E::Let(l), Some(table)) => {
                            let at = site(file, l.pat.span)?;
                            let Some(Label::Let { selector, .. }) =
                                table.accept(Self::candidate(file, l.pat)?)
                            else {
                                return Err(Error::Choices);
                            };
                            let label = Label::Let {
                                pattern: at,
                                selector,
                            };
                            check(0, l.pat, selector)?;
                            (label, l.init)
                        }
                        (E::Let(_), None) | (_, Some(_)) => return Err(Error::Choices),
                        (_, None) => {
                            // An ordinary if always takes its first arm
                            // on true. Ask which value below the typed
                            // negations would do that at the MIR switch.
                            let mut operand = cond;
                            let mut needed = true;
                            while let E::Unary(hir::UnOp::Not, inner) = operand.kind {
                                if types.type_dependent_def_id(operand.hir_id).is_some()
                                    || !types.expr_ty(inner).is_bool()
                                {
                                    return Err(Error::Choices);
                                }
                                needed = !needed;
                                operand = inner;
                            }
                            if switch.then_value() != Some(needed) {
                                return Err(Error::Choices);
                            }
                            (Label::Then, cond)
                        }
                    };
                    alternatives.push((label, Some(yes)));
                    alternatives.push((
                        if no.is_some() {
                            Label::Else
                        } else {
                            Label::Skip
                        },
                        no,
                    ));
                    input
                }
                (E::Match(cond, arms, hir::MatchSource::Normal), Some(table)) => {
                    for (index, a) in arms.iter().enumerate() {
                        let at = site(file, a.pat.span)?;
                        let Some(Label::Case { selector, .. }) = table.label(
                            index,
                            Self::candidate(file, a.pat)?,
                            Self::fallback(a.pat),
                        ) else {
                            return Err(Error::Choices);
                        };
                        let label = Label::Case {
                            pattern: at,
                            selector,
                        };
                        check(index, a.pat, selector)?;
                        if a.guard.is_some() {
                            return Err(Error::Choices);
                        }
                        alternatives.push((label, Some(a.body)));
                    }
                    cond
                }
                _ => return Err(Error::Choices),
            };
            let test = site(file, subject.span)?;
            let (selected, _) = switch.select(c).ok_or(Error::Choices)?;
            let candidates = switch.matching.as_ref().map_or(c.arity, |m| m.len());
            if c.test != test || candidates != alternatives.len() || selected >= alternatives.len()
            {
                return Err(Error::Choices);
            }
            let mut arms = vec![];
            for (i, (label, body)) in alternatives.into_iter().enumerate() {
                arms.push(Arm {
                    options: match &switch.matching {
                        Some(m) => m.options(i).ok_or(Error::Choices)?.to_vec(),
                        None => vec![],
                    },
                    label,
                    body: body
                        .map(|b| site(file, b.span.source_callsite()))
                        .transpose()?,
                });
                if selected == i {
                    route.selected.insert(e.hir_id, body);
                } else if let Some(body) = body {
                    route.skipped.push(body.span.source_callsite());
                }
            }
            route.tests.push_back((
                c,
                Fork {
                    extent: site(file, e.span)?,
                    join: choice_end(file, e.span)?,
                    test,
                    arms,
                },
            ));
        }
        if choices.next().is_some() {
            return Err(Error::Choices);
        }
        syntax.assignments.retain(|e| route.entered(e.span));
        syntax.addresses.retain(|e| route.entered(e.span));
        syntax.stars.retain(|e| route.entered(e.span));
        syntax.calculations.retain(|(e, _)| route.entered(e.span));
        // Inventory all generated invocations against the body,
        // then expect a sink only on the selected visit.
        syntax
            .calls
            .retain(|e| e.span.from_expansion() || route.entered(e.span));
        syntax.potential.retain(|e| route.entered(e.span));
        Ok(route)
    }
}

// The compiler can put the last transfer on any enclosing
// block or choice. Walk one route from the receiving place to
// its leaf. Keep the first delay and every intervening transfer.
enum Destination {
    Value,
    // Unit permits a semicolon immediately before delivery.
    Unit(Option<Site>),
    // Replacement adds one final move beyond the whole RHS.
    Replace(Site),
}

fn receipt<'tcx>(
    file: &File,
    types: &rustc_middle::ty::TypeckResults<'tcx>,
    route: &Route<'tcx>,
    mut e: &'tcx hir::Expr<'tcx>,
    destination: Destination,
) -> Check<Receipt> {
    let mut transfers = Vec::new();
    let mut delay = None;
    let mut brace = None;
    let unit = matches!(destination, Destination::Unit(_));
    match destination {
        Destination::Value => {}
        Destination::Unit(scope) => brace = scope,
        Destination::Replace(at) => {
            delay = Some(site(file, e.span)?);
            transfers.push(Transfer::Move(at));
        }
    }
    let mut chosen = false;
    while !e.span.from_expansion() {
        let (next, extent) = if let Some(arm) = route.selected.get(&e.hir_id) {
            // An unbraced match arm has its own delivery point.
            chosen = true;
            brace = None;
            (*arm, site(file, e.span)?)
        } else if let E::Block(b, _) = e.kind {
            let scope = site(file, b.span)?;
            brace = Some(scope);
            (b.expr, scope)
        } else {
            break;
        };
        let Some(next) = next else {
            if !unit || delay.is_some() {
                return Err(Error::Destination);
            }
            return Ok(Receipt {
                point: extent.end - 1,
                brace: Some(extent),
                arm_value: None,
                transfers,
            });
        };
        if !types.expr_adjustments(e).is_empty() && types.expr_ty_adjusted(e).is_ref() {
            delay.get_or_insert(extent);
            adjustment(types, e, &mut transfers)?;
        }
        e = next;
    }
    let leaf = site(file, e.span.source_callsite())?;
    let point = if let Some(at) = delay {
        brace = Some(at);
        at.end
    } else if unit {
        brace.map_or(leaf.end, |s| s.end - 1)
    } else {
        leaf.end
    };
    Ok(Receipt {
        point,
        brace,
        arm_value: (chosen && !unit).then_some(leaf),
        transfers,
    })
}

fn adjustment<'tcx>(
    types: &rustc_middle::ty::TypeckResults<'tcx>,
    rhs: &'tcx hir::Expr<'tcx>,
    transfers: &mut Vec<Transfer>,
) -> Check<()> {
    let rustc_middle::ty::Ref(_, _, m) = *types.expr_ty_adjusted(rhs).kind() else {
        return Err(Error::Destination);
    };
    use rustc_middle::ty::adjustment::{
        Adjust, AllowTwoPhase, AutoBorrow, AutoBorrowMutability as M, DerefAdjustKind,
    };
    let last = types
        .expr_adjustments(rhs)
        .last()
        .ok_or(Error::Destination)?;
    let Adjust::Borrow(AutoBorrow::Ref(mode)) = last.kind else {
        return Err(Error::Destination);
    };
    let kind = match mode {
        M::Not => BorrowKind::Shared,
        M::Mut {
            allow_two_phase_borrow: AllowTwoPhase::No,
        } => BorrowKind::Mutable,
        M::Mut {
            allow_two_phase_borrow: AllowTwoPhase::Yes,
        } => BorrowKind::Reserved,
    };
    if m.is_mut() != (kind != BorrowKind::Shared) {
        return Err(Error::Destination);
    }
    transfers.push(Transfer::Reborrow(kind));
    // The private conversion has one more input reborrow
    // before the overloaded Deref call. Both sides of it
    // must be checked even if the arm ends in another choice.
    if types
        .expr_adjustments(rhs)
        .iter()
        .any(|s| matches!(s.kind, Adjust::Deref(DerefAdjustKind::Overloaded(_))))
    {
        transfers.push(Transfer::Slice);
        transfers.push(Transfer::Reborrow(BorrowKind::Shared));
    }
    Ok(())
}

#[derive(PartialEq)]
enum End {
    // The compiled local already includes its terminator. A free
    // block or a braced invocation can end without one.
    Complete,
    Semicolon,
    Tail,
}

// Begin at the compiled expression or local, never the statement
// span. Read from the previous end, not from a proposed boundary
// that might start in a comment. Require exactly the missing
// parentheses, the real semicolon or the entire margin to the brace.
fn enclosure(file: &File, after: usize, brace: usize, anchor: Site, finish: End) -> Check<Site> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let mut start = anchor.start;
    let mut end = anchor.end;
    let mut depth = 0usize;
    let mut pos = after;
    let left = file.text.get(after..start).ok_or(Error::Source)?;
    for token in tokenize(left, FrontmatterAllowed::No) {
        match token.kind {
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
            K::Semi if depth == 0 => (),
            K::OpenParen => {
                start = start.min(pos);
                depth += 1;
            }
            _ => return Err(Error::Source),
        }
        pos += token.len as usize;
    }
    pos = end;
    let right = file.text.get(end..brace).ok_or(Error::Source)?;
    let mut tokens = tokenize(right, FrontmatterAllowed::No);
    while depth != 0 || finish != End::Complete {
        let Some(token) = tokens.next() else {
            if finish == End::Tail && depth == 0 {
                break;
            }
            return Err(Error::Source);
        };
        pos += token.len as usize;
        match token.kind {
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
            K::CloseParen if depth != 0 => {
                end = pos;
                depth -= 1;
            }
            K::Semi if depth == 0 && finish == End::Semicolon => {
                end = pos;
                break;
            }
            _ => return Err(Error::Source),
        }
    }
    file.range(start, end).ok_or(Error::Source)
}

// A let extends through its *first* top-level semicolon.
// Parenthesized operands, blocks and array types can contain
// semicolons of their own. A following empty statement is separate.
fn declaration(text: &str) -> bool {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let mut depth = 0usize;
    let mut at = 0;
    for t in tokenize(text, FrontmatterAllowed::No) {
        at += t.len as usize;
        match t.kind {
            K::OpenBrace | K::OpenParen | K::OpenBracket => depth += 1,
            K::CloseBrace | K::CloseParen | K::CloseBracket if depth > 0 => depth -= 1,
            K::Semi if depth == 0 => return at == text.len(),
            _ => (),
        }
    }
    false
}

impl Outline {
    pub fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        file: &File,
        def: LocalDefId,
        b: &Body<'tcx>,
        program: &lowered::Program,
        via: &[Choice],
    ) -> Check<Self> {
        let body = tcx.hir_body_owned_by(def);
        let E::Block(block, _) = body.value.kind else {
            return Err(Error::Scope);
        };
        let outer = site(file, block.span)?;
        let types = tcx.typeck(def);
        let mut syntax = Syntax::default();
        syntax.visit_body(body);
        let formats = &program.formats;
        let mut route = Route::read(tcx, file, types, &mut syntax, via, program)?;
        let last = block.expr.or_else(|| match block.stmts.last()?.kind {
            S::Semi(e) => Some(e),
            _ => None,
        });
        let returned = last.and_then(|e| match e.kind {
            E::Ret(arg) => arg,
            _ => None,
        });
        let tail = returned
            .or(block.expr)
            .map(|e| {
                let destination = if b.return_ty().is_unit() {
                    Destination::Unit(returned.is_none().then_some(outer))
                } else {
                    Destination::Value
                };
                if program.result.is_mutable_reference() {
                    // Include the outer body's final reborrow. This
                    // delivery precedes the close of its own scope.
                    let mut tail = receipt(file, types, &route, body.value, destination)?;
                    if tail.delay() != Some(outer) || tail.point != outer.end {
                        return Err(Error::Destination);
                    }
                    tail.point -= 1;
                    Ok(tail)
                } else {
                    receipt(file, types, &route, e, destination)
                }
            })
            .transpose()?;

        let mut intervals = vec![];
        let mut discards = vec![];
        let mut temporary = HashSet::new();
        let mut match_statements = BTreeMap::new();
        let mut detached = BTreeMap::new();
        let mut unit_tails = HashMap::new();
        let mut declarations = BTreeMap::new();
        let mut implicit = HashSet::new();
        for param in body.params {
            let hir::PatKind::Binding(_, _, ident, None) = param.pat.kind else {
                return Err(Error::Binding);
            };
            let name = file
                .binding(param.pat.span, ident.name)
                .map_err(|_| Error::Binding)?;
            declarations.insert(
                name.start,
                (param.pat, site(file, param.span)?, outer, None),
            );
        }
        let mut blocks = Vec::new();
        // This inventory is over the entire function. A skipped arm
        // reserves its names but cannot require a mention or a transfer.
        let mut frames = Vec::new();
        let mut decisions = BTreeMap::new();
        let mut collect = |pat: &'tcx hir::Pat<'tcx>,
                           subject: &'tcx hir::Expr<'tcx>,
                           arm: &'tcx hir::Expr<'tcx>,
                           conditional: bool,
                           single: bool|
         -> Check<()> {
            let mut names = Names::default();
            names.visit_pat(pat);
            if names.0.is_empty() {
                return Ok(());
            }
            let head = site(file, pat.span)?;
            let body = site(file, arm.span.source_callsite())?;
            let scope = file.range(head.start, body.end).ok_or(Error::Scope)?;
            let declared = if conditional {
                let brace = file
                    .range(body.start, body.start + 1)
                    .ok_or(Error::Source)?;
                if file.original_text(brace) != Some("{") {
                    return Err(Error::Source);
                }
                brace
            } else {
                use rustc_lexer::{tokenize, FrontmatterAllowed};
                let text = file.original_text(head).ok_or(Error::Source)?;
                let len = tokenize(text, FrontmatterAllowed::No)
                    .last()
                    .ok_or(Error::Source)?
                    .len as usize;
                file.range((head.end - len).max(file.lines[head.last - 1]), head.end)
                    .ok_or(Error::Source)?
            };
            let entered = route.entered(arm.span);
            if entered {
                frames.push(scope)
            }
            for p in names.0 {
                let hir::PatKind::Binding(_, _, ident, _) = p.kind else {
                    return Err(Error::Binding);
                };
                let name = site(file, ident.span)?;
                if !implicit.insert(name.start)
                    || declarations
                        .insert(name.start, (p, declared, scope, Some(subject)))
                        .is_some()
                    || decisions.insert(name.start, (entered, single)).is_some()
                {
                    return Err(Error::Binding);
                }
            }
            Ok(())
        };
        for e in &syntax.branches {
            match e.kind {
                E::If(test, yes, _) => {
                    if let E::Let(l) = test.kind {
                        collect(l.pat, l.init, yes, true, false)?
                    }
                }
                E::Match(input, arms, hir::MatchSource::Normal) => {
                    for a in arms {
                        collect(a.pat, input, a.body, false, arms.len() == 1)?
                    }
                }
                _ => return Err(Error::Choices),
            }
        }
        for frame in syntax.blocks {
            let scope = site(file, frame.span)?;
            let entered = route.entered(frame.span);
            let mut statements = Vec::new();
            let mut start = scope.start + 1;
            let mut row = scope.first;
            for s in frame.stmts {
                let (anchor, finish) = match s.kind {
                    S::Let(l) => {
                        let local = site(file, l.span)?;
                        if !declaration(file.original_text(local).ok_or(Error::Source)?) {
                            return Err(Error::Source);
                        }
                        (local, End::Complete)
                    }
                    S::Semi(e) => (site(file, e.span.source_callsite())?, End::Semicolon),
                    S::Expr(e) => (site(file, e.span.source_callsite())?, End::Complete),
                    S::Item(_) => return Err(Error::Source),
                };
                let next = enclosure(file, start, scope.end - 1, anchor, finish)?;
                if entered {
                    intervals.push(Between {
                        start,
                        row,
                        next,
                        left: statements.last().copied(),
                    });
                }
                statements.push(next);
                // An ungrouped unit expression with block already
                // completes a statement. A following semicolon can
                // stand alone. Still check the full compiled extent.
                let completed = match s.kind {
                    S::Semi(e)
                        if !e.span.from_expansion()
                            && types.expr_ty(e).is_unit()
                            && matches!(e.kind, E::If(..) | E::Match(..) | E::Block(..))
                            && !file
                                .original_text(next)
                                .ok_or(Error::Source)?
                                .starts_with('(') =>
                    {
                        anchor
                    }
                    _ => next,
                };
                if entered
                    && completed.end != next.end
                    && detached.insert(next.end, completed).is_some()
                {
                    return Err(Error::Source);
                }
                if entered
                    && matches!(
                        s.kind,
                        S::Semi(hir::Expr {
                            kind: E::Match(..),
                            ..
                        })
                    )
                    && match_statements.insert(anchor.start, next).is_some()
                {
                    return Err(Error::Source);
                }
                (start, row) = (completed.end, completed.last);
                match s.kind {
                    S::Let(l) => {
                        let simple = matches!(
                            l.pat.kind,
                            hir::PatKind::Binding(hir::BindingMode(hir::ByRef::No, _), _, _, None)
                        );
                        let mut names = Names::default();
                        names.visit_pat(l.pat);
                        if entered && names.0.is_empty() {
                            let rhs = l.init.ok_or(Error::Binding)?;
                            let E::Path(q) = rhs.kind else {
                                return Err(Error::Binding);
                            };
                            let Res::Local(id) = types.qpath_res(&q, rhs.hir_id) else {
                                return Err(Error::Binding);
                            };
                            if !types.expr_adjustments(rhs).is_empty() {
                                return Err(Error::Binding);
                            }
                            route.mentions.push((
                                id,
                                site(file, rhs.span)?,
                                site(file, l.pat.span)?,
                            ));
                        }
                        for p in names.0 {
                            let hir::PatKind::Binding(_, _, ident, _) = p.kind else {
                                return Err(Error::Binding);
                            };
                            let name = site(file, ident.span)?;
                            if !simple {
                                implicit.insert(name.start);
                            }
                            if declarations
                                .insert(name.start, (p, next, scope, l.init))
                                .is_some()
                            {
                                return Err(Error::Binding);
                            }
                        }
                    }
                    S::Semi(e) if entered && types.expr_ty(e).is_unit() => {
                        // Date the disposal from the enclosing statement.
                        // Only a direct implicit slice of a fresh String
                        // can use this path. Replay needs the actual Drop.
                        if let E::MethodCall(_, _, [arg], _) = e.kind {
                            if let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, inner) =
                                arg.kind
                            {
                                if matches!(inner.kind, E::MethodCall(..))
                                    && super::tracked_result(types.expr_ty(inner))
                                {
                                    discards.push(next);
                                    temporary.insert(inner.hir_id);
                                }
                            }
                        }
                    }
                    S::Semi(e) | S::Expr(e)
                        if entered && super::tracked_result(types.expr_ty(e)) =>
                    {
                        discards.push(next)
                    }
                    _ => {}
                }
            }
            if let Some(e) = frame.expr {
                let anchor = site(file, e.span.source_callsite())?;
                let next = enclosure(file, start, scope.end - 1, anchor, End::Tail)?;
                if entered {
                    intervals.push(Between {
                        start,
                        row,
                        next,
                        left: statements.last().copied(),
                    });
                }
                statements.push(next);
                (start, row) = (next.end, next.last);
                // A statement can intercept an inner block's unit
                // tail. This is a property of the result and its
                // enclosure, independent of how it was written.
                if scope != outer && types.expr_ty(e).is_unit() {
                    unit_tails.insert(e.hir_id, scope.last);
                }
            }
            if entered {
                blocks.push((scope, statements));
            }
            if (scope != outer || returned.is_none())
                && frame.expr.is_none_or(|e| types.expr_ty(e).is_unit())
            {
                let next = site(file, frame.span.with_lo(frame.span.hi() - BytePos(1)))?;
                if entered {
                    intervals.push(Between {
                        start,
                        row,
                        next,
                        left: None,
                    });
                }
            }
        }
        intervals.sort_by_key(|g| g.start);
        discards.sort_by_key(|s| s.end);

        let mut roots = vec![];
        for debug in &b.var_debug_info {
            let VarDebugInfoContents::Place(p) = debug.value else {
                return Err(Error::Binding);
            };
            if formats.bindings.contains(&p.local) {
                continue;
            }
            let name = file
                .binding(debug.source_info.span, debug.name)
                .map_err(|_| Error::Binding)?;
            roots.push((name, debug.name, p.local));
        }
        // Pair the unnamed subjects with the source decisions,
        // including decisions skipped on this visit. A pattern can
        // precede its subject in the text of an if let.
        let mut private = HashMap::new();
        let mut prepared = BTreeMap::new();
        for (&local, subject) in &program.subjects {
            if private.insert(subject.at.start, (local, subject)).is_some() {
                return Err(Error::Binding);
            }
        }
        for e in &syntax.branches {
            let (rhs, yes) = match e.kind {
                E::If(test, yes, _) => match test.kind {
                    E::Let(l) => (l.init, Some(yes)),
                    _ => continue,
                },
                E::Match(input, _, hir::MatchSource::Normal) => (input, None),
                _ => return Err(Error::Choices),
            };
            let at = site(file, rhs.span)?;
            let Some((local, s)) = private.remove(&at.start) else {
                if matches!(rhs.kind, E::AddrOf(hir::BorrowKind::Ref, ..)) {
                    return Err(Error::Binding);
                }
                continue;
            };
            let d = &b.local_decls[local];
            let name = match rhs.kind {
                E::AddrOf(hir::BorrowKind::Ref, m, _)
                    if matches!(*d.ty.kind(),rustc_middle::ty::Ref(_,_,k) if k==m)
                        && s.operator.start
                            == file.ungrouped(rhs).map_err(|_| Error::Binding)?.start
                        && file.original_text(s.operator) == Some("&") =>
                {
                    "&"
                }
                E::Call(..) | E::MethodCall(..) | E::Struct(..) | E::Path(..)
                    if !d.ty.is_ref()
                        && d.mutability.is_mut()
                        && s.operator == file.final_token(at) =>
                {
                    "()"
                }
                _ => return Err(Error::Binding),
            };
            // The temporary of a let expression ends inside its
            // condition. The match expression contains its join.
            let begin = match e.kind {
                E::If(condition, ..) => site(file, condition.span)?.start,
                _ => site(file, e.span)?.start,
            };
            let scope = file.range(begin, s.end.end).ok_or(Error::Scope)?;
            if at != s.at
                || !types.expr_adjustments(rhs).is_empty()
                || yes.is_some_and(|y| site(file, y.span).ok().is_none_or(|t| t.end != scope.end))
                || prepared.insert(s.operator.start, (scope, rhs)).is_some()
            {
                return Err(Error::Binding);
            }
            let name = rustc_span::Symbol::intern(name);
            roots.push((s.operator, name, local));
            if route.entered(e.span) {
                frames.push(scope)
            }
        }
        if !private.is_empty() {
            return Err(Error::Binding);
        }
        roots.sort_by_key(|(s, _, _)| {
            prepared
                .get(&s.start)
                .map_or(s.start, |(scope, _)| scope.start)
        });
        let mut patterns = HashMap::new();
        let mut subjects = BTreeMap::new();
        let mut vars: Vec<Var> = vec![];
        let mut slot = vec![None; b.local_decls.len()];
        let mut stores = Vec::new();
        let mut ids = HashMap::new();
        for (index, (token, name, local)) in roots.into_iter().enumerate() {
            let d = &b.local_decls[local];
            let kind = lowered::classify(tcx, file, d.ty, d.source_info.span)
                .map_err(|_| Error::Binding)?;
            let root = program.roots.get(index).ok_or(Error::Binding)?;
            if root.local != local.index()
                || root.token != token
                || root.name != name.as_str()
                || root.ty != kind
            {
                return Err(Error::Binding);
            }
            if let Some((scope, rhs)) = prepared.get(&token.start) {
                let entered = route.entered(rhs.span);
                let at = site(file, rhs.span)?;
                if ids.insert(rhs.hir_id, index).is_some() {
                    return Err(Error::Binding);
                }
                if entered {
                    stores.push(Store {
                        target: Target::direct(Place::named(index, token)),
                        rhs: at,
                        receipt: receipt(file, types, &route, rhs, Destination::Value)?,
                    });
                }
                vars.push(Var {
                    subject: Some(at),
                    name: name.to_string(),
                    token,
                    kind,
                    mutable: root.mutable,
                    entered,
                    members: root.members.clone(),
                    declared: at,
                    scope: *scope,
                    arm: true,
                    uninitialized: false,
                    local,
                });
                slot[local.index()] = Some(index);
                continue;
            }
            let (pat, declared, scope, init) =
                declarations.remove(&token.start).ok_or(Error::Binding)?;
            let hir::PatKind::Binding(_, id, ident, _) = pat.kind else {
                return Err(Error::Binding);
            };
            if site(file, ident.span)? != token
                || ident.name != name
                || ids.insert(id, index).is_some()
            {
                return Err(Error::Binding);
            }
            if local.index() <= b.arg_count && local.index() != index + 1 {
                return Err(Error::Binding);
            }
            let decision = decisions.get(&token.start);
            let entered = decision.map_or_else(|| route.entered(pat.span), |p| p.0);
            if let Some(rhs) = init.filter(|_| entered) {
                let target = Target::direct(Place::named(index, token));
                if implicit.contains(&token.start) {
                    let subject = match rhs.kind {
                        E::Unary(hir::UnOp::Deref, pointer) if decision.is_some() => pointer,
                        _ => rhs,
                    };
                    let (id, at) = match subject.kind {
                        _ if decision.is_some_and(|d| !d.1) && ids.contains_key(&rhs.hir_id) => {
                            (rhs.hir_id, None)
                        }
                        E::Path(hir::QPath::Resolved(_, p)) => {
                            let Res::Local(id) = p.res else {
                                return Err(Error::Binding);
                            };
                            (
                                id,
                                Some(site(
                                    file,
                                    p.segments.last().ok_or(Error::Binding)?.ident.span,
                                )?),
                            )
                        }
                        _ => return Err(Error::Binding),
                    };
                    let slot = *ids.get(&id).ok_or(Error::Binding)?;
                    let source = vars.get(slot).ok_or(Error::Binding)?;
                    let mut base = Place::named(slot, at.unwrap_or(source.token)).supplying(token);
                    let rhs = site(file, rhs.span)?;
                    let at = site(file, pat.span.with_hi(ident.span.hi()))?;
                    let input = (rhs, source.local);
                    if decision.is_some() {
                        base.arrival = Some(declared);
                    }
                    if decision.is_none_or(|p| p.1)
                        && *subjects.entry(rhs.start).or_insert(input) != input
                        || patterns
                            .insert(
                                local,
                                Binding {
                                    at,
                                    dest: target.place,
                                    rhs,
                                    base,
                                },
                            )
                            .is_some()
                    {
                        return Err(Error::Binding);
                    }
                } else {
                    let destination = if kind == Kind::UNIT {
                        Destination::Unit(None)
                    } else {
                        Destination::Value
                    };
                    stores.push(Store {
                        target,
                        rhs: site(file, rhs.span.source_callsite())?,
                        receipt: receipt(file, types, &route, rhs, destination)?,
                    });
                }
            }
            let uninitialized = index >= b.arg_count && init.is_none();
            vars.push(Var {
                subject: None,
                members: root.members.clone(),
                name: name.to_string(),
                token,
                kind: kind.clone(),
                mutable: d.mutability.is_mut(),
                declared,
                scope,
                entered,
                arm: decision.is_some(),
                uninitialized,
                local,
            });
            slot[local.index()] = Some(index);
        }
        if !declarations.is_empty() {
            return Err(Error::Binding);
        }
        // An ordinary method loan borrows the receiver. An existing
        // &T sent to a local shared receiver, String::as_str or
        // an inherent str method supplies a copy. A written
        // & contributes its own place.
        for &e in &syntax.calls {
            let E::MethodCall(_, receiver, _, _) = e.kind else {
                continue;
            };
            if e.span.from_expansion()
                || !types.expr_ty_adjusted(receiver).is_ref()
                || matches!(receiver.kind, E::AddrOf(..))
            {
                continue;
            }
            // For a string slice MIR passes the reference returned by
            // indexing. The loan on the base has its own site.
            if matches!(receiver.kind, E::Index(..)) && types.expr_ty(receiver).is_str() {
                continue;
            }
            let method = types
                .type_dependent_def_id(e.hir_id)
                .ok_or(Error::Binding)?;
            let copy = matches!(
                types.expr_ty(receiver).kind(),
                rustc_middle::ty::Ref(_, _, hir::Mutability::Not)
            ) && ((method.is_local() && tcx.inherent_impl_of_assoc(method).is_some())
                || tcx.is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), method)
                || tcx.inherent_impl_of_assoc(method).is_some_and(|imp| {
                    tcx.type_of(imp)
                        .instantiate_identity()
                        .skip_norm_wip()
                        .is_str()
                }));
            if !copy {
                syntax.addresses.push(receiver);
            }
        }
        // A reference path passed by name may be reborrowed without
        // an ampersand. Locate the token here. Only an actual MIR Ref
        // and its projection can establish the mode and the place.
        for &e in &syntax.potential {
            if matches!(e.kind, E::Path(..))
                && matches!(
                    types.expr_ty(e).kind(),
                    rustc_middle::ty::Ref(_, _, hir::Mutability::Mut)
                )
                && matches!(
                    types.expr_adjustments(e).last().map(|a| &a.kind),
                    Some(rustc_middle::ty::adjustment::Adjust::Borrow(_))
                )
            {
                syntax.addresses.push(e);
            }
        }
        syntax.addresses.sort_by_key(|e| e.span.lo());
        syntax.addresses.dedup_by_key(|e| e.hir_id);
        let mut borrows = VecDeque::new();
        // Of the written dereferences, remove those that form
        // places for a borrow or a store. The remaining occurrences
        // must each be reached by a distinct copy instruction.
        let place = |e: &hir::Expr<'tcx>| -> Check<Target> {
            let (expression, path) = match e.kind {
                E::Unary(hir::UnOp::Deref, ptr) => (ptr, TargetPath::Through(None)),
                E::Field(mut base, ident) => {
                    while let E::Field(inner, _) = base.kind {
                        base = inner;
                    }
                    let mark = token(file, ident.span, false)?;
                    match base.kind {
                        E::Unary(hir::UnOp::Deref, ptr) => (ptr, TargetPath::Through(Some(mark))),
                        _ if types.expr_ty(base).is_ref() => {
                            (base, TargetPath::Through(Some(mark)))
                        }
                        _ => (base, TargetPath::Field(mark)),
                    }
                }
                _ => (e, TargetPath::Binding),
            };
            let E::Path(hir::QPath::Resolved(_, p)) = expression.kind else {
                return Err(Error::Binding);
            };
            let Res::Local(id) = p.res else {
                return Err(Error::Binding);
            };
            let slot = *ids.get(&id).ok_or(Error::Binding)?;
            let token = token(file, expression.span, false)?;
            Ok(Target {
                place: Place::named(slot, token),
                path,
            })
        };
        let mut places = HashSet::new();
        for address in syntax.addresses {
            if temporary.remove(&address.hir_id) {
                continue;
            }
            places.insert(address.hir_id);
            borrows.push_back(place(address)?.place);
        }
        if !temporary.is_empty() {
            return Err(Error::Binding);
        }
        let mut updates = HashMap::new();
        let mut direct = HashMap::new();
        let mut choices = vec![];
        for e in syntax.assignments {
            let (left, rhs) = match e.kind {
                E::Assign(left, rhs, _) | E::AssignOp(_, left, rhs) => (left, rhs),
                _ => return Err(Error::Destination),
            };
            places.insert(left.hir_id);
            let target = place(left)?;
            if matches!(e.kind, E::AssignOp(..)) {
                updates.insert(e.hir_id, target);
            } else if let E::Assign(
                _,
                rhs @ hir::Expr {
                    kind: E::Tup([_, ..]),
                    ..
                },
                _,
            ) = e.kind
            {
                direct.insert(
                    rhs.hir_id,
                    (target, site(file, left.span)?, site(file, e.span)?),
                );
            }
            if route.selected.contains_key(&rhs.hir_id) {
                let slot = target.place.slot;
                if target.path == TargetPath::Binding && vars[slot].kind.is_reference() {
                    // Even for a replacement the RHS crosses
                    // the join in its own private operand. Check
                    // its whole transfer chain at this store.
                    stores.push(Store {
                        target,
                        rhs: site(file, rhs.span.source_callsite())?,
                        receipt: receipt(
                            file,
                            types,
                            &route,
                            rhs,
                            Destination::Replace(site(file, e.span)?),
                        )?,
                    });
                    continue;
                }
                // A drop uses just the place span. Ask about the
                // type of *p here, not the pointer in p's slot.
                let env = rustc_middle::ty::TypingEnv::post_analysis(tcx, def.to_def_id());
                choices.push(Assignment {
                    local: vars[slot].local,
                    update: matches!(e.kind, E::AssignOp(..)),
                    target,
                    install: site(
                        file,
                        if crate::steps::query::properties(tcx, env, types.expr_ty(left))
                            .needs_drop()
                        {
                            left.span
                        } else {
                            e.span
                        },
                    )?,
                    choice: site(file, rhs.span)?,
                    supply: receipt(file, types, &route, rhs, Destination::Value)?,
                });
            }
            let mut operand = rhs.span.source_callsite();
            if rhs.span.from_expansion() {
                // Count only parentheses between the left place and
                // the macro. Ignore grouping around the assignment.
                use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
                let prefix = left.span.with_hi(operand.lo()).with_lo(left.span.hi());
                let text = file
                    .original_text(site(file, prefix)?)
                    .ok_or(Error::Source)?;
                let mut at = prefix.lo();
                for t in tokenize(text, FrontmatterAllowed::No) {
                    if t.kind == K::OpenParen {
                        let assignment = super::construction::without_groups(file, e)?;
                        operand = assignment.with_lo(at);
                        break;
                    }
                    at = at + BytePos(t.len);
                }
            }
            stores.push(Store {
                target,
                rhs: site(file, operand)?,
                receipt: Receipt {
                    transfers: vec![],
                    point: site(file, e.span)?.end,
                    brace: None,
                    arm_value: None,
                },
            });
        }
        let mut loads = BTreeMap::new();
        for e in syntax
            .stars
            .into_iter()
            .filter(|e| !places.contains(&e.hir_id))
        {
            let E::Unary(hir::UnOp::Deref, operand) = e.kind else {
                return Err(Error::Operand);
            };
            let source = place(e)?.place;
            let base = site(file, operand.span)?;
            if loads.insert(source.token.start, (source, base)).is_some() {
                return Err(Error::Operand);
            }
        }
        // Inside-out on equal ends, even when the left tokens are
        // written in the reverse order of their actual writes.
        stores.sort_by_key(|s| (s.receipt.point, Reverse(s.target.place.token.start)));
        let mut calculations = vec![];
        for (e, rhs) in syntax.calculations {
            let target = updates.remove(&e.hir_id);
            let end = if target.is_some() {
                rhs.span.source_callsite()
            } else {
                super::construction::without_groups(file, e)?
            };
            calculations.push(Calculation {
                site: site(file, e.span)?,
                target,
                finish: site(file, end)?.last,
            });
        }
        calculations.sort_by_key(|c| (c.site.end, Reverse(c.site.start)));
        let mut calls = BTreeMap::new();
        let mut arguments = vec![];
        let mut vectors = program
            .vectors
            .calls
            .values()
            .map(|v| (v.site.start, v))
            .collect::<BTreeMap<_, _>>();
        if vectors.len() != program.vectors.calls.len() {
            return Err(Error::Operand);
        }
        let mut generated = formats
            .calls
            .iter()
            .map(|op| (op.site.start, op))
            .collect::<BTreeMap<_, _>>();
        if generated.len() != formats.calls.len() {
            return Err(Error::Operand);
        }
        for e in syntax.calls {
            if e.span.from_expansion() {
                let outer = site(file, e.span.source_callsite())?;
                if let Some(v) = vectors.remove(&outer.start) {
                    let E::Call(f, []) = e.kind else {
                        return Err(Error::Operand);
                    };
                    let annotation = b
                        .user_type_annotations
                        .get(v.annotation)
                        .ok_or(Error::Operand)?;
                    if outer != v.site
                        || e.span.ctxt().outer_expn() != v.invocation.id
                        || f.span != annotation.span
                        || types.user_provided_types().get(f.hir_id) != Some(&*annotation.user_ty)
                    {
                        return Err(Error::Operand);
                    }
                    continue;
                }
                let op = generated.remove(&outer.start).ok_or(Error::Operand)?;
                if op.site != outer {
                    return Err(Error::Operand);
                }
                if !route.entered(e.span) {
                    continue;
                }
                let wait = unit_tails.get(&e.hir_id).copied().unwrap_or(0);
                if op.site != outer
                    || calls
                        .insert(
                            op.path.start,
                            Call {
                                definition: None,
                                sites: vec![],
                                point: outer.end,
                                finish: outer.last,
                                wait,
                            },
                        )
                        .is_some()
                {
                    return Err(Error::Operand);
                }
                continue;
            }
            if let E::Index(receiver, _, brackets) = e.kind {
                let path = site(file, brackets)?;
                let call = Call {
                    sites: vec![site(file, receiver.span)?],
                    definition: Some(
                        types
                            .type_dependent_def_id(e.hir_id)
                            .ok_or(Error::Operand)?,
                    ),
                    point: path.end,
                    finish: path.last,
                    wait: 0,
                };
                if calls.insert(path.start, call).is_some() {
                    return Err(Error::Operand);
                }
                continue;
            }
            let (callee, receiver, args, finish, definition) = match e.kind {
                E::Call(f, args) => {
                    let rustc_middle::ty::FnDef(id, _) = *types.expr_ty(f).kind() else {
                        return Err(Error::Operand);
                    };
                    if matches!(tcx.def_kind(id), hir::def::DefKind::Ctor(..)) {
                        syntax.potential.push(e);
                        continue;
                    }
                    (f.span, None, args, free_call_end(file, e.span, f.span)?, id)
                }
                // Rustc retains a separate span from the name of the
                // method through the closing ')' of its arguments.
                E::MethodCall(s, recv, args, inputs) => (
                    s.ident.span,
                    Some(recv),
                    args,
                    site(file, inputs)?.last,
                    types
                        .type_dependent_def_id(e.hir_id)
                        .ok_or(Error::Operand)?,
                ),
                _ => return Err(Error::Operand),
            };
            let wait = unit_tails.get(&e.hir_id).copied().unwrap_or(0);
            let path = token(file, callee, true)?;
            for (index, arg) in receiver.into_iter().chain(args).enumerate() {
                if route.selected.contains_key(&arg.hir_id) {
                    arguments.push(Argument {
                        call: path,
                        index,
                        choice: site(file, arg.span)?,
                        supply: receipt(file, types, &route, arg, Destination::Value)?,
                    });
                }
            }
            let outer = site(file, e.span)?;
            let point = outer.end;
            if calls
                .insert(
                    path.start,
                    Call {
                        sites: if types.expr_ty(e).is_ref() {
                            receiver
                                .into_iter()
                                .chain(args)
                                .map(|arg| site(file, arg.span.source_callsite()))
                                .collect::<Check<Vec<_>>>()?
                        } else {
                            vec![]
                        },
                        definition: Some(definition),
                        point,
                        wait,
                        finish,
                    },
                )
                .is_some()
            {
                return Err(Error::Operand);
            }
        }
        if !generated.is_empty() || !vectors.is_empty() {
            return Err(Error::Operand);
        }
        let mut builds = vec![];
        for e in syntax.potential {
            if let E::Path(ref q) = e.kind {
                // The head Self of Self(n) is itself a path, with
                // a function type. Only the enclosing call builds.
                if !types.expr_ty(e).is_adt()
                    || !matches!(
                        types.qpath_res(q, e.hir_id),
                        Res::Def(hir::def::DefKind::Ctor(_, hir::def::CtorKind::Const), _)
                            | Res::SelfCtor(_)
                    )
                {
                    continue;
                }
            }
            builds.push(super::construction::locate(
                file,
                e,
                direct.remove(&e.hir_id),
            )?);
        }
        if !direct.is_empty() {
            return Err(Error::Destination);
        }
        builds.sort_by_key(|b| (b.site.end, Reverse(b.site.start)));
        route.mentions.sort_by_key(|m| m.1.start);
        let mentions = route
            .mentions
            .into_iter()
            .map(|(id, subject, pattern)| {
                let slot = *ids.get(&id).ok_or(Error::Binding)?;
                if !vars[slot].entered {
                    return Err(Error::Binding);
                }
                Ok(Mention {
                    slot,
                    subject,
                    pattern,
                })
            })
            .collect::<Check<_>>()?;
        Ok(Self {
            subjects,
            patterns,
            tests: route.tests,
            mentions,
            builds: builds.into(),
            block: outer,
            blocks,
            frames,
            intervals,
            tail,
            vars,
            borrows,
            loads,
            stores: stores.into(),
            stages: stages(tcx, file, b, program, &slot, choices, arguments)?,
            slot,
            calculations: calculations.into(),
            calls,
            discards: discards.into(),
            match_statements,
            detached,
        })
    }

    // Keep each original compiler extent for comparison. An insertion
    // before an optional ';' makes it a separate empty statement. All
    // the effects at its former end precede that insertion, including
    // a drop of the subject and storage ends of argument temporaries.
    pub fn completion(&self, extent: Site) -> Site {
        self.detached.get(&extent.end).copied().unwrap_or(extent)
    }

    // A printed name alone cannot identify a trait item. Check the
    // actual function operand against this particular occurrence.
    pub fn take_call(&mut self, path: Site, definition: Option<DefId>) -> Check<Call> {
        self.calls
            .remove(&path.start)
            .filter(|call| call.definition == definition)
            .ok_or(Error::Operand)
    }

    pub fn named(&self, local: Local) -> Option<Slot> {
        self.slot[local.index()]
    }
}

struct Assignment {
    local: Local,
    update: bool,
    target: Target,
    install: Site,
    choice: Site,
    supply: Receipt,
}

struct Argument {
    call: Site,
    index: usize,
    choice: Site,
    supply: Receipt,
}

// Work backwards from the actual consuming move. A replacing store
// has the span of just the left side. The cleanup copy of the
// store is never an alternative on the normal graph.
fn stages<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    b: &Body<'tcx>,
    program: &lowered::Program,
    slots: &[Option<Slot>],
    choices: Vec<Assignment>,
    arguments: Vec<Argument>,
) -> Check<BTreeMap<Local, Stage>> {
    use rustc_middle::mir::{Location, Operand, Rvalue, StatementKind, TerminatorKind};
    let mut stages = BTreeMap::new();
    if choices.is_empty() && arguments.is_empty() {
        return Ok(stages);
    }
    let mut sites = BTreeMap::new();
    let count = choices.len() + arguments.len();
    for assignment in choices {
        let s = assignment.install;
        let key = (assignment.local, s.start, s.end);
        if sites.insert(key, assignment).is_some() {
            return Err(Error::Destination);
        }
    }
    let mut by_call = BTreeMap::new();
    for a in arguments {
        if by_call.insert((a.call.start, a.index), a).is_some() {
            return Err(Error::Operand);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for (block, data) in b.basic_blocks.iter_enumerated() {
        if data.is_cleanup {
            continue;
        }
        for (statement_index, s) in data.statements.iter().enumerate() {
            let StatementKind::Assign(pair) = &s.kind else {
                continue;
            };
            let dst = pair.0.local;
            if slots[dst.index()].is_none() {
                continue;
            }
            let Some(at) = file.original_site(s.source_info.span) else {
                continue;
            };
            let Some(a) = sites.remove(&(dst, at.start, at.end)) else {
                continue;
            };
            let consume = Location {
                block,
                statement_index,
            };
            let src = if a.update {
                // Overflow checks can put the operands in a different
                // statement. Follow the checked operation from the store
                // to its second input, even if the first is a dereference.
                use crate::steps::arithmetic::Step;
                let Some(Step::Compute { source, .. }) = program.arithmetic.steps.get(&consume)
                else {
                    return Err(Error::Destination);
                };
                let StatementKind::Assign(op) =
                    &b[source.block].statements[source.statement_index].kind
                else {
                    return Err(Error::Destination);
                };
                let Rvalue::BinaryOp(_, args) = &op.1 else {
                    return Err(Error::Destination);
                };
                if !matches!(args.0, Operand::Copy(p) if p == pair.0) {
                    return Err(Error::Destination);
                }
                args.1.place().and_then(|p| p.as_local())
            } else if let Rvalue::Use(Operand::Move(p)) = &pair.1 {
                p.as_local()
            } else {
                None
            }
            .ok_or(Error::Destination)?;
            if slots[src.index()].is_some()
                || src == rustc_middle::mir::RETURN_PLACE
                || matches!(a.target.path, TargetPath::Through(_)) != pair.0.is_indirect()
                || lowered::place_type(tcx, b, pair.0, true) != Some(b.local_decls[src].ty)
                || !seen.insert(a.target.place.token.start)
            {
                return Err(Error::Destination);
            }
            let stage = Stage {
                receiver: Receiver::Assignment(a.target),
                choice: a.choice,
                supply: a.supply,
                consume,
            };
            if stages.insert(src, stage).is_some() {
                return Err(Error::Destination);
            }
        }

        // The same call can receive several selected values. Require
        // the exact operand position as well as the call token.
        // A generated call has only its expansion's own inputs.
        // The ordinary consumer must use a written callee.
        if !by_call.is_empty() && program.invocation(b.terminator_loc(block)).is_none() {
            let TerminatorKind::Call {
                func: Operand::Constant(callee),
                args,
                ..
            } = &data.terminator().kind
            else {
                continue;
            };
            let call = token(file, callee.span, true)?;
            for (index, arg) in args.iter().enumerate() {
                let Some(a) = by_call.remove(&(call.start, index)) else {
                    continue;
                };
                let Operand::Move(p) = arg.node else {
                    return Err(Error::Operand);
                };
                let src = p.as_local().ok_or(Error::Operand)?;
                if a.call != call
                    || site(file, arg.span)? != a.choice
                    || slots[src.index()].is_some()
                    || src == rustc_middle::mir::RETURN_PLACE
                    || !seen.insert(a.choice.start)
                {
                    return Err(Error::Operand);
                }
                let stage = Stage {
                    receiver: Receiver::Argument { call, index },
                    choice: a.choice,
                    supply: a.supply,
                    consume: b.terminator_loc(block),
                };
                if stages.insert(src, stage).is_some() {
                    return Err(Error::Operand);
                }
            }
        }
    }
    if stages.len() != count || !by_call.is_empty() || !sites.is_empty() {
        return Err(Error::Destination);
    }
    Ok(stages)
}
