//! The normal path comes from MIR. To place its operations in the
//! source we also need the ends of expressions, the lexical intervals
//! of declarations and statement boundaries that emit no instruction.
//! All points are byte boundaries. A display row alone cannot order
//! a receipt, inner drops and a later operation on that same row.
use super::{Check, Error};
use crate::steps::{
    file::{File, Site},
    lowered,
    words::Ground,
    written::{Place, Slot, Target},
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
    pub name: String,
    pub token: Site,
    pub kind: Kind,
    pub mutable: bool,
    pub declared: Site,
    pub scope: Site,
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
    pub target: Target,
    pub point: usize,
    pub brace: Option<Site>,
}

pub(super) struct Call {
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
    pub last: Option<usize>,
}

pub(super) struct Outline {
    pub block: Site,
    pub blocks: Vec<(Site, Vec<Site>)>,
    pub intervals: Vec<Between>,
    pub tail: Option<usize>,
    pub unit_at_brace: bool,
    pub vars: Vec<Var>,
    slot: Vec<Option<Slot>>,
    pub builds: VecDeque<super::construction::SiteOfBuild>,
    pub stores: VecDeque<Store>,
    pub borrows: VecDeque<Place>,
    // Base token to its place and the end of the operand of '*'.
    pub loads: BTreeMap<usize, (Place, usize)>,
    pub calculations: VecDeque<Calculation>,
    pub calls: BTreeMap<usize, Call>,
    // A resolved operator has the extent of its entire expression
    // as the constant operand of its call instruction.
    operators: BTreeMap<(usize, usize), Site>,
    pub discards: VecDeque<Site>,
}

pub(super) fn site(file: &File, span: Span) -> Check<Site> {
    // The raw bounds in HIR and MIR are evidence. No expression
    // shortening or extension by the written reader applies here.
    if span.from_expansion() {
        return Err(Error::Source);
    }
    file.original_site(span).ok_or(Error::Source)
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

fn operator<'tcx>(
    e: &hir::Expr<'tcx>,
) -> Option<(Span, &'tcx hir::Expr<'tcx>, &'tcx hir::Expr<'tcx>)> {
    match e.kind {
        E::Binary(op, l, r) => Some((op.span, l, r)),
        E::AssignOp(op, l, r) => Some((op.span, l, r)),
        _ => None,
    }
}

#[derive(Default)]
struct Syntax<'tcx> {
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
            crate::steps::expansion::visit_written_inputs(e, self);
            return;
        }
        match e.kind {
            E::Unary(hir::UnOp::Deref, _) => {
                self.stars.push(e);
            }
            E::Assign(..) => self.assignments.push(e),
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

// A simple let and the return place can receive an inner tail
// directly. A final unit expression permits an edit adding ';' before
// the delivery, so use its enclosing close as the delivery boundary.
fn receipt(
    file: &File,
    mut e: &hir::Expr<'_>,
    unit: bool,
    mut brace: Option<Site>,
) -> Check<(usize, Option<Site>)> {
    while let E::Block(b, _) = e.kind {
        if e.span.from_expansion() {
            break;
        }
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
        chain: &crate::steps::lowered::Chain,
    ) -> Check<Self> {
        let formats = &chain.formats;
        let body = tcx.hir_body_owned_by(def);
        let E::Block(block, _) = body.value.kind else {
            return Err(Error::Scope);
        };
        let outer = site(file, block.span)?;
        let types = tcx.typeck(def);
        let mut syntax = Syntax::default();
        syntax.visit_body(body);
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
                receipt(
                    file,
                    e,
                    b.return_ty().is_unit(),
                    returned.is_none().then_some(outer),
                )
            })
            .transpose()?;
        let unit_at_brace = b.return_ty().is_unit() && tail.is_some_and(|(_, b)| b.is_some());
        let tail = tail.map(|(p, _)| p);

        let mut intervals = vec![];
        let mut discards = vec![];
        let mut unit_tails = HashMap::new();
        let mut declarations = BTreeMap::new();
        for param in body.params {
            let name = token(file, param.pat.span, false)?;
            declarations.insert(
                name.start,
                (param.pat, site(file, param.span)?, outer, None),
            );
        }
        let mut blocks = Vec::new();
        for frame in syntax.blocks {
            let scope = site(file, frame.span)?;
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
                statements.push(next);
                intervals.push(Between { start, row, next });
                (start, row) = (next.end, next.last);
                match s.kind {
                    S::Let(l) => {
                        let name = token(file, l.pat.span, false)?;
                        declarations.insert(name.start, (l.pat, next, scope, l.init));
                    }
                    S::Semi(e) | S::Expr(e) if super::tracked_result(types.expr_ty(e)) => {
                        discards.push(next)
                    }
                    _ => {}
                }
            }
            if let Some(e) = frame.expr {
                let anchor = site(file, e.span.source_callsite())?;
                let next = enclosure(file, start, scope.end - 1, anchor, End::Tail)?;
                statements.push(next);
                intervals.push(Between { start, row, next });
                (start, row) = (next.end, next.last);
                // A statement can intercept an inner block's unit
                // tail. This is a property of the result and its
                // enclosure, independent of how it was written.
                if scope != outer && types.expr_ty(e).is_unit() {
                    unit_tails.insert(e.hir_id, scope.last);
                }
            }
            blocks.push((scope, statements));
            if (scope != outer || returned.is_none())
                && frame.expr.is_none_or(|e| types.expr_ty(e).is_unit())
            {
                let next = site(file, frame.span.with_lo(frame.span.hi() - BytePos(1)))?;
                intervals.push(Between { start, row, next });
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
            let name = token(file, debug.source_info.span, false)?;
            roots.push((name, debug.name, p.local));
        }
        roots.sort_by_key(|(s, _, _)| s.start);
        let mut vars = vec![];
        let mut slot = vec![None; b.local_decls.len()];
        let mut stores = Vec::new();
        let mut ids = HashMap::new();
        for (index, (token, name, local)) in roots.into_iter().enumerate() {
            let d = &b.local_decls[local];
            let kind = lowered::classify(tcx, file, d.ty, d.source_info.span)
                .map_err(|_| Error::Binding)?;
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
            if let Some(rhs) = init {
                let (point, brace) = match rhs.kind {
                    E::Block(b, None) if kind.is_mutable_reference() => {
                        // A private reborrow will have to deliver the
                        // result after this block, even across nested
                        // closes. Require the instruction at the store.
                        let block = site(file, b.span)?;
                        (block.end, Some(block))
                    }
                    _ => receipt(file, rhs, kind == Kind::Value(Ground::Unit), None)?,
                };
                stores.push(Store {
                    target: Target::direct(Place { slot: index, token }),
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
        // A reference path passed by name may be reborrowed without
        // an ampersand. Locate the token here. Only an actual MIR Ref
        // and its projection can establish the mode and the place.
        for &e in &syntax.potential {
            if matches!(e.kind, E::Path(..))
                && types.expr_ty(e).is_ref()
                && !types.expr_adjustments(e).is_empty()
                && (matches!(
                    types.expr_ty(e).kind(),
                    rustc_middle::ty::Ref(_, _, hir::Mutability::Mut)
                ) || types.expr_adjustments(e).iter().any(|a| {
                    matches!(
                        a.kind,
                        rustc_middle::ty::adjustment::Adjust::Deref(
                            rustc_middle::ty::adjustment::DerefAdjustKind::Overloaded(_)
                        )
                    )
                }))
            {
                syntax.addresses.push(e);
            }
        }
        let named_place = |e: &hir::Expr<'tcx>| match e.kind {
            E::Path(ref q) => matches!(types.qpath_res(q, e.hir_id), hir::def::Res::Local(_)),
            E::Unary(hir::UnOp::Deref, _) => true,
            _ => false,
        };
        let mut operators = BTreeMap::new();
        for &(e, _) in &syntax.calculations {
            if types.type_dependent_def_id(e.hir_id).is_none() {
                continue;
            }
            let Some((token, left, right)) = operator(e) else {
                continue;
            };
            let at = site(file, e.span)?;
            if operators
                .insert((at.start, at.end), site(file, token)?)
                .is_some()
            {
                return Err(Error::Source);
            }
            syntax.calls.push(e);
            for part in [left, right] {
                if types.expr_ty_adjusted(part).is_ref() && named_place(part) {
                    syntax.addresses.push(part);
                }
            }
        }
        // Only a borrowed receiver contributes a place here. For
        // (*p).take() a value receiver still needs a separate load.
        for call in &syntax.calls {
            if let E::MethodCall(_, receiver, _, _) = call.kind {
                if types.expr_ty_adjusted(receiver).is_ref() && named_place(receiver) {
                    syntax.addresses.push(receiver);
                }
            }
        }
        syntax.addresses.sort_by_key(|e| e.span.lo());
        syntax.addresses.dedup_by_key(|e| e.hir_id);
        let mut borrows = VecDeque::new();
        // Of the written dereferences, remove those that form
        // places for a borrow or a store. The remaining occurrences
        // must each be reached by a distinct copy instruction.
        let place = |e: &hir::Expr<'tcx>| -> Check<Target> {
            let (expression, through) = match e.kind {
                E::Unary(hir::UnOp::Deref, ptr) => (ptr, true),
                _ => (e, false),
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
                place: Place { slot, token },
                through,
            })
        };
        let mut places = HashSet::new();
        for address in syntax.addresses {
            if !named_place(address) {
                // A fresh whole is identified by its producing instruction.
                // It has no name for this queue.
                continue;
            }
            places.insert(address.hir_id);
            borrows.push_back(place(address)?.place);
        }
        let mut updates = HashMap::new();
        let mut direct = HashMap::new();
        for e in syntax.assignments {
            if types.type_dependent_def_id(e.hir_id).is_some() {
                continue;
            }
            let left = match e.kind {
                E::Assign(left, _, _) | E::AssignOp(_, left, _) => left,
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
            stores.push(Store {
                target,
                point: site(file, e.span)?.end,
                brace: None,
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
            let row = site(file, operand.span)?.last;
            if loads.insert(source.token.start, (source, row)).is_some() {
                return Err(Error::Operand);
            }
        }
        // Inside-out on equal ends, even when the left tokens are
        // written in the reverse order of their actual writes.
        stores.sort_by_key(|s| (s.point, Reverse(s.target.place.token.start)));
        let mut calculations = vec![];
        for (e, rhs) in syntax.calculations {
            if operator(e).is_some() && types.type_dependent_def_id(e.hir_id).is_some() {
                continue;
            }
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
        let mut vectors = chain
            .vectors
            .calls
            .values()
            .map(|v| (v.site.start, v))
            .collect::<BTreeMap<_, _>>();
        if vectors.len() != chain.vectors.calls.len() {
            return Err(Error::Operand);
        }
        let mut generated = formats
            .calls
            .iter()
            .map(|op| (op.site.start, op))
            .collect::<BTreeMap<_, _>>();
        let mut builds = vec![];
        for e in syntax.calls {
            if e.span.from_expansion() {
                let outer = site(file, e.span.source_callsite())?;
                if let Some(v) = vectors.remove(&outer.start) {
                    builds.push(super::construction::vector(file, b, types, e, v)?);
                    continue;
                }
                let op = generated.remove(&outer.start).ok_or(Error::Operand)?;
                let wait = unit_tails.get(&e.hir_id).copied().unwrap_or(0);
                if op.site != outer
                    || calls
                        .insert(
                            op.path.start,
                            Call {
                                definition: None,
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
            let (callee, args, finish, definition) = match e.kind {
                E::Binary(..) | E::AssignOp(..) => {
                    let (span, _, right) = operator(e).ok_or(Error::Operand)?;
                    (
                        span,
                        std::slice::from_ref(right),
                        site(file, right.span.source_callsite())?.last,
                        types
                            .type_dependent_def_id(e.hir_id)
                            .ok_or(Error::Operand)?,
                    )
                }
                E::Call(f, args) => {
                    let rustc_middle::ty::FnDef(id, _) = *types.expr_ty(f).kind() else {
                        return Err(Error::Operand);
                    };
                    if matches!(tcx.def_kind(id), hir::def::DefKind::Ctor(..)) {
                        syntax.potential.push(e);
                        continue;
                    }
                    (f.span, args, free_call_end(file, e.span, f.span)?, id)
                }
                // Rustc retains a separate span from the name of the
                // method through the closing ')' of its arguments.
                E::MethodCall(s, _, args, inputs) => (
                    s.ident.span,
                    args,
                    site(file, inputs)?.last,
                    types
                        .type_dependent_def_id(e.hir_id)
                        .ok_or(Error::Operand)?,
                ),
                _ => return Err(Error::Operand),
            };
            let mut wait = unit_tails.get(&e.hir_id).copied().unwrap_or(0);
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
            let point = outer.end;
            if calls
                .insert(
                    path.start,
                    Call {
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
        for e in syntax.potential {
            if let E::Path(ref q) = e.kind {
                if !matches!(
                    types.qpath_res(q, e.hir_id),
                    Res::Def(hir::def::DefKind::Ctor(_, hir::def::CtorKind::Const), _)
                ) {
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
            builds: builds.into(),
            block: outer,
            blocks,
            intervals,
            tail,
            unit_at_brace,
            vars,
            slot,
            borrows,
            loads,
            stores: stores.into(),
            calculations: calculations.into(),
            calls,
            operators,
            discards: discards.into(),
        })
    }

    pub fn callee(
        &mut self,
        file: &File,
        span: Span,
        source: rustc_middle::mir::CallSource,
    ) -> Check<Site> {
        let expression = site(file, span)?;
        match self.operators.remove(&(expression.start, expression.end)) {
            Some(operator) if source == rustc_middle::mir::CallSource::OverloadedOperator => {
                Ok(operator)
            }
            None if source == rustc_middle::mir::CallSource::Normal => token(file, span, true),
            _ => Err(Error::Operand),
        }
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
