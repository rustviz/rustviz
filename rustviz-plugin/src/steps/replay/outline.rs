//! The normal path comes from MIR. To place its operations in the
//! source we also need the ends of expressions, the lexical intervals
//! of declarations and statement boundaries that emit no instruction.
//! All points are byte boundaries. A display row alone cannot order
//! a receipt, inner drops and a later operation on that same row.
use super::{Check, Error};
use crate::steps::{
    file::{File, Site},
    history::{Arm, Fork, Label},
    lowered,
    paths::Choice,
    written::{Place, Slot},
    Kind,
};
use rustc_hir::{
    self as hir,
    def::Res,
    def_id::LocalDefId,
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
    pub name: String,
    pub token: Site,
    pub kind: Kind,
    pub mutable: bool,
    pub declared: Site,
    pub scope: Site,
    pub entered: bool,
    pub uninitialized: bool,
    pub local: Local,
    pub initializer_close: Option<usize>,
}

pub(super) struct Between {
    pub start: usize,
    pub row: usize,
    pub next: Site,
}

pub(super) struct Store {
    pub place: Place,
    pub point: usize,
    pub brace: Option<Site>,
}

pub(super) struct Call {
    pub sites: Vec<Site>,
    pub finish: usize,
    pub point: usize,
    pub wait: usize,
}

pub(super) struct Calculation {
    pub site: Site,
    pub target: Option<Place>,
    pub last: Option<usize>,
}

pub(super) struct Outline {
    pub tests: VecDeque<(Choice, Fork)>,
    pub block: Site,
    pub blocks: Vec<(Site, Vec<Site>)>,
    pub intervals: Vec<Between>,
    pub tail: Option<usize>,
    pub vars: Vec<Var>,
    slot: Vec<Option<Slot>>,
    pub builds: VecDeque<super::construction::SiteOfBuild>,
    pub stores: VecDeque<Store>,
    pub borrows: VecDeque<Place>,
    /// Only the two source tokens. MIR supplies the field index.
    pub projection: Option<(Place, Site)>,
    pub calculations: VecDeque<Calculation>,
    pub calls: BTreeMap<usize, Call>,
    pub discards: VecDeque<Site>,
}

pub(super) fn site(file: &File, span: Span) -> Check<Site> {
    file.written(span).map_err(|_| Error::Source)
}

pub(super) fn token(file: &File, span: Span, path: bool) -> Check<Site> {
    file.token(span, path).map_err(|_| Error::Source)
}

#[derive(Default)]
struct Syntax<'tcx> {
    branches: Vec<&'tcx hir::Expr<'tcx>>,
    blocks: Vec<&'tcx hir::Block<'tcx>>,
    assignments: Vec<&'tcx hir::Expr<'tcx>>,
    addresses: Vec<&'tcx hir::Expr<'tcx>>,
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
        // Keep only the written invocation in the lexical outline.
        if e.span.from_expansion() {
            self.calls.push(e);
            return;
        }
        match e.kind {
            E::If(..) | E::Match(_, _, hir::MatchSource::Normal) => self.branches.push(e),
            E::Assign(..) => self.assignments.push(e),
            E::AddrOf(_, _, p) => self.addresses.push(p),
            E::AssignOp(_, _, rhs) => {
                self.assignments.push(e);
                self.calculations.push((e, rhs));
            }
            E::Binary(_, _, rhs) => self.calculations.push((e, rhs)),
            E::Unary(_, arg) if !matches!(arg.kind, E::Lit(_)) => self.calculations.push((e, arg)),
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

    fn read(
        file: &File,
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
            let &c = choices.next().ok_or(Error::Choices)?;
            let mut matching = program.switches.values().filter(|s| s.test == c.test);
            let switch = matching.next().ok_or(Error::Choices)?;
            if matching.next().is_some() {
                return Err(Error::Choices);
            }
            let mut alternatives = vec![];
            let subject = match (e.kind, &switch.matching) {
                (E::If(cond, yes, no), None) => {
                    alternatives.push((Label::Then, Some(yes)));
                    alternatives.push((
                        if no.is_some() {
                            Label::Else
                        } else {
                            Label::Skip
                        },
                        no,
                    ));
                    cond
                }
                (E::Match(cond, arms, hir::MatchSource::Normal), Some(table)) => {
                    for (index, a) in arms.iter().enumerate() {
                        let at = site(file, a.pat.span)?;
                        let wildcard = matches!(a.pat.kind, hir::PatKind::Wild);
                        let label = table.label(index, at, wildcard).ok_or(Error::Choices)?;
                        alternatives.push((label, Some(a.body)));
                    }
                    cond
                }
                _ => return Err(Error::Choices),
            };
            let test = site(file, subject.span)?;
            if c.test != test || c.arity != alternatives.len() || c.arm >= alternatives.len() {
                return Err(Error::Choices);
            }
            let mut arms = vec![];
            for (i, (label, body)) in alternatives.into_iter().enumerate() {
                arms.push(Arm {
                    label,
                    body: body.map(|b| site(file, b.span)).transpose()?,
                });
                if c.arm == i {
                    route.selected.insert(e.hir_id, body);
                } else if let Some(body) = body {
                    route.skipped.push(body.span);
                }
            }
            route.tests.push_back((
                c,
                Fork {
                    extent: site(file, e.span)?,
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
        syntax.calculations.retain(|(e, _)| route.entered(e.span));
        syntax.calls.retain(|e| route.entered(e.span));
        syntax.potential.retain(|e| route.entered(e.span));
        Ok(route)
    }
}

// A simple let and the return place can receive an inner tail
// directly. A final unit expression permits an edit adding ';' before
// the delivery, so use its enclosing close as the delivery boundary.
fn receipt<'tcx>(
    file: &File,
    route: &Route<'tcx>,
    mut e: &'tcx hir::Expr<'tcx>,
    unit: bool,
    mut brace: Option<Site>,
) -> Check<(usize, Option<Site>)> {
    while !e.span.from_expansion() {
        if let Some(selected) = route.selected.get(&e.hir_id) {
            let Some(arm) = *selected else {
                let extent = site(file, e.span)?;
                return Ok((extent.end - 1, Some(extent)));
            };
            // An unbraced match arm has its own delivery point.
            brace = None;
            e = arm;
            continue;
        }
        let E::Block(b, _) = e.kind else { break };
        let scope = site(file, b.span)?;
        brace = Some(scope);
        let Some(tail) = b.expr else {
            return Ok((scope.end - 1, brace));
        };
        e = tail;
    }
    let point = site(file, e.span.source_callsite())?.end;
    Ok((
        if unit {
            brace.map_or(point, |s| s.end - 1)
        } else {
            point
        },
        brace,
    ))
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
        let route = Route::read(file, &mut syntax, via, program)?;
        // The enclosing return occupies the entire last interval. Only
        // its operand is delivered, without a following gap even for ().
        let last = block.expr.or_else(|| match block.stmts.last()?.kind {
            S::Semi(e) => Some(e),
            _ => None,
        });
        let returned = last.and_then(|e| match e.kind {
            E::Ret(Some(arg)) => Some(arg),
            _ => None,
        });
        let tail = returned
            .or(block.expr)
            .map(|e| {
                receipt(
                    file,
                    &route,
                    e,
                    b.return_ty().is_unit(),
                    returned.is_none().then_some(outer),
                )
                .map(|p| p.0)
            })
            .transpose()?;

        let mut intervals = vec![];
        let mut discards = vec![];
        let mut temporary = HashSet::new();
        let mut unit_calls = HashMap::new();
        let mut declarations = BTreeMap::new();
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
                        if !file.snippet(local).ends_with(';') {
                            return Err(Error::Source);
                        }
                        (local, End::Complete)
                    }
                    S::Semi(e) => (site(file, e.span.source_callsite())?, End::Semicolon),
                    S::Expr(e) => (site(file, e.span.source_callsite())?, End::Complete),
                    S::Item(_) => return Err(Error::Source),
                };
                let next = enclosure(file, start, scope.end - 1, anchor, finish)?;
                statements.push(next);
                if entered {
                    intervals.push(Between { start, row, next });
                }
                // An ungrouped unit expression with block already
                // completes a statement. A following semicolon can
                // stand alone. Still check the full compiled extent.
                let completed = match s.kind {
                    S::Semi(e)
                        if !e.span.from_expansion()
                            && types.expr_ty(e).is_unit()
                            && matches!(e.kind, E::If(..) | E::Match(..) | E::Block(..))
                            && !file.snippet(next).starts_with('(') =>
                    {
                        anchor
                    }
                    _ => next,
                };
                (start, row) = (completed.end, completed.last);
                match s.kind {
                    S::Let(l) => {
                        let name = token(file, l.pat.span, false)?;
                        declarations.insert(name.start, (l.pat, next, scope, l.init));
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
                                    && super::whole_value(types.expr_ty(inner))
                                {
                                    discards.push(next);
                                    temporary.insert(inner.hir_id);
                                }
                            }
                        }
                    }
                    S::Semi(e) | S::Expr(e) if entered && super::whole_value(types.expr_ty(e)) => {
                        discards.push(next)
                    }
                    _ => {}
                }
            }
            if let Some(e) = frame.expr {
                let anchor = site(file, e.span.source_callsite())?;
                let next = enclosure(file, start, scope.end - 1, anchor, End::Tail)?;
                statements.push(next);
                if entered {
                    intervals.push(Between { start, row, next });
                }
                (start, row) = (next.end, next.last);
                if types.expr_ty(e).is_unit()
                    && scope != outer
                    && (e.span.from_expansion()
                        || matches!(e.kind, E::Call(..) | E::MethodCall(..)))
                {
                    unit_calls.insert(e.hir_id, scope.last);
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
                    intervals.push(Between { start, row, next });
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
        roots.sort_by_key(|(s, _, _)| s.start);
        let mut vars = vec![];
        let mut slot = vec![None; b.local_decls.len()];
        let mut stores = Vec::new();
        let mut ids = HashMap::new();
        for (index, (token, name, local)) in roots.into_iter().enumerate() {
            let d = &b.local_decls[local];
            let kind =
                lowered::classify(tcx, d.ty, d.source_info.span).map_err(|_| Error::Binding)?;
            let (pat, declared, scope, init) =
                declarations.remove(&token.start).ok_or(Error::Binding)?;
            let hir::PatKind::Binding(_, id, ident, None) = pat.kind else {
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
            let entered = route.entered(pat.span);
            if let Some(rhs) = init.filter(|_| entered) {
                let (point, brace) = receipt(file, &route, rhs, kind == Kind::UNIT, None)?;
                stores.push(Store {
                    place: Place { slot: index, token },
                    point,
                    brace,
                });
            }
            let uninitialized = index >= b.arg_count && init.is_none();
            vars.push(Var {
                name: name.to_string(),
                token,
                kind,
                mutable: d.mutability.is_mut(),
                declared,
                scope,
                entered,
                uninitialized,
                local,
                initializer_close: match init.map(|e| &e.kind) {
                    Some(E::Block(frame, _)) if !frame.span.from_expansion() => {
                        Some(site(file, frame.span)?.last)
                    }
                    _ => None,
                },
            });
            slot[local.index()] = Some(index);
        }
        if !declarations.is_empty() {
            return Err(Error::Binding);
        }
        // A receiver that already has type &T supplies a copy. In
        // (&s).as_str() the address of s is recorded separately by
        // AddrOf. The outer shared reborrow needs no second address.
        for &e in &syntax.calls {
            let E::MethodCall(_, receiver, _, _) = e.kind else {
                continue;
            };
            if !e.span.from_expansion()
                && !matches!(
                    types.expr_ty(receiver).kind(),
                    rustc_middle::ty::Ref(_, _, hir::Mutability::Not)
                )
            {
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
                && !types.expr_adjustments(e).is_empty()
            {
                syntax.addresses.push(e);
            }
        }
        syntax.addresses.sort_by_key(|e| e.span.lo());
        syntax.addresses.dedup_by_key(|e| e.hir_id);
        let mut borrows = VecDeque::new();
        let mut projection = None;
        for expression in syntax.addresses {
            if temporary.remove(&expression.hir_id) {
                continue;
            }
            let (base, field) = match expression.kind {
                E::Field(e, ident) => (e, Some(site(file, ident.span)?)),
                _ => (expression, None),
            };
            let E::Path(hir::QPath::Resolved(_, p)) = base.kind else {
                return Err(Error::Binding);
            };
            let Res::Local(id) = p.res else {
                return Err(Error::Binding);
            };
            let slot = *ids.get(&id).ok_or(Error::Binding)?;
            let token = token(file, base.span, false)?;
            let place = Place { slot, token };
            if let Some(field) = field {
                if projection.replace((place, field)).is_some() {
                    return Err(Error::Binding);
                }
            } else {
                borrows.push_back(place);
            }
        }
        if !temporary.is_empty() {
            return Err(Error::Binding);
        }
        let mut updates = HashMap::new();
        let mut direct = HashMap::new();
        for e in syntax.assignments {
            let left = match e.kind {
                E::Assign(left, _, _) | E::AssignOp(_, left, _) => left,
                _ => return Err(Error::Destination),
            };
            let E::Path(hir::QPath::Resolved(_, p)) = left.kind else {
                return Err(Error::Binding);
            };
            let Res::Local(id) = p.res else {
                return Err(Error::Binding);
            };
            let slot = *ids.get(&id).ok_or(Error::Binding)?;
            let token = token(file, left.span, false)?;
            if matches!(e.kind, E::AssignOp(..)) {
                updates.insert(e.hir_id, Place { slot, token });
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
                    (
                        Place { slot, token },
                        site(file, left.span)?,
                        site(file, e.span)?,
                    ),
                );
            }
            stores.push(Store {
                place: Place { slot, token },
                point: site(file, e.span)?.end,
                brace: None,
            });
        }
        // Inside-out on equal ends, even when the left tokens are
        // written in the reverse order of their actual writes.
        stores.sort_by_key(|s| (s.point, Reverse(s.place.token.start)));
        let mut calculations = vec![];
        for (e, rhs) in syntax.calculations {
            // A block forces its consumer to wait. An immediate literal
            // contributes its own row, even if no instruction reads it.
            let last = match rhs.kind {
                E::Block(b, _) => Some(site(file, b.span)?.last),
                E::Lit(_) => Some(token(file, rhs.span, false)?.first),
                E::Unary(_, arg) if matches!(arg.kind, E::Lit(_)) => {
                    Some(token(file, rhs.span, false)?.first)
                }
                _ => None,
            };
            calculations.push(Calculation {
                site: site(file, e.span)?,
                target: updates.remove(&e.hir_id),
                last,
            });
        }
        calculations.sort_by_key(|c| (c.site.end, Reverse(c.site.start)));
        let mut calls = BTreeMap::new();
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
                let wait = unit_calls.get(&e.hir_id).copied().unwrap_or(0);
                if op.site != outer
                    || calls
                        .insert(
                            op.path.start,
                            Call {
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
            let (callee, receiver, args) = match e.kind {
                E::Call(f, _)
                    if matches!(*types.expr_ty(f).kind(),
                    rustc_middle::ty::FnDef(id,_) if matches!(tcx.def_kind(id),hir::def::DefKind::Ctor(..))) =>
                {
                    syntax.potential.push(e);
                    continue;
                }
                E::Call(f, args) => (f.span, None, args),
                E::MethodCall(s, recv, args, _) => (s.ident.span, Some(recv), args),
                _ => return Err(Error::Operand),
            };
            let mut wait = unit_calls.get(&e.hir_id).copied().unwrap_or(0);
            for arg in args {
                if let E::Block(b, _) = arg.kind {
                    if arg.span.from_expansion() {
                        continue;
                    }
                    wait = wait.max(site(file, b.span)?.last);
                }
            }
            let path = token(file, callee, true)?;
            let outer = site(file, e.span)?;
            let (point, finish) = (outer.end, outer.last);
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
        Ok(Self {
            tests: route.tests,
            builds: builds.into(),
            block: outer,
            blocks,
            intervals,
            tail,
            vars,
            slot,
            borrows,
            projection,
            stores: stores.into(),
            calculations: calculations.into(),
            calls,
            discards: discards.into(),
        })
    }

    pub fn named(&self, local: Local) -> Option<Slot> {
        self.slot[local.index()]
    }
}
