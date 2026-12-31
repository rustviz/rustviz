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
    collections::{BTreeMap, HashMap, VecDeque},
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
    pub blocks: Vec<Site>,
    pub intervals: Vec<Between>,
    pub tail: Option<usize>,
    pub vars: Vec<Var>,
    slot: Vec<Option<Slot>>,
    pub builds: VecDeque<super::construction::SiteOfBuild>,
    pub stores: VecDeque<Store>,
    pub borrows: VecDeque<Place>,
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
            E::MethodCall(_, receiver, [], _) => {
                self.addresses.push(receiver);
                self.calls.push(e);
            }
            E::Tup([_, ..]) | E::Struct(..) | E::Path(..) => self.potential.push(e),
            E::Call(..) => self.calls.push(e),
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

// Check independently that the block extent is precisely the
// compiled tail, allowing only matched grouping around its anchor.
fn check_enclosure(file: &File, extent: Site, anchor: Site) -> Check<()> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let count = |range, expected| {
        let text = file.text.get(range).ok_or(Error::Source)?;
        let mut n = 0usize;
        for token in tokenize(text, FrontmatterAllowed::No) {
            match token.kind {
                K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
                k if k == expected => n += 1,
                _ => return Err(Error::Source),
            }
        }
        Ok(n)
    };
    let opens = count(extent.start..anchor.start, K::OpenParen)?;
    let closes = count(anchor.end..extent.end, K::CloseParen)?;
    if opens != closes {
        return Err(Error::Source);
    }
    Ok(())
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
        let returned = block.stmts.last().and_then(|s| match s.kind {
            S::Semi(hir::Expr {
                kind: E::Ret(Some(arg)),
                ..
            }) => Some(*arg),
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
        let mut unit_calls = HashMap::new();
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
            let mut ranges = file.statements(frame.span).map_err(|_| Error::Source)?;
            let scope = ranges.block;
            let entered = route.entered(frame.span);
            if entered {
                blocks.push(scope);
            }
            let mut start = scope.start + 1;
            let mut row = scope.first;
            for s in frame.stmts {
                let next = ranges.next(s).map_err(|_| Error::Source)?;
                if entered {
                    intervals.push(Between { start, row, next });
                }
                (start, row) = (next.end, next.last);
                match s.kind {
                    S::Let(l) => {
                        let name = token(file, l.pat.span, false)?;
                        declarations.insert(name.start, (l.pat, next, scope, l.init));
                    }
                    S::Semi(e) | S::Expr(e) if entered && super::whole_value(types.expr_ty(e)) => {
                        discards.push(next)
                    }
                    _ => {}
                }
            }
            if let Some(e) = frame.expr {
                let next = ranges.tail().map_err(|_| Error::Source)?;
                check_enclosure(file, next, site(file, e.span.source_callsite())?)?;
                if entered {
                    intervals.push(Between { start, row, next });
                }
                if !types.expr_ty(e).is_unit() {
                    continue;
                }
                (start, row) = (next.end, next.last);
                if scope != outer && (e.span.from_expansion() || matches!(e.kind, E::Call(..))) {
                    unit_calls.insert(e.hir_id, scope.last);
                }
            }
            if scope != outer || returned.is_none() {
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
        let mut borrows = VecDeque::new();
        for expression in syntax.addresses {
            let E::Path(hir::QPath::Resolved(_, p)) = expression.kind else {
                return Err(Error::Binding);
            };
            let Res::Local(id) = p.res else {
                return Err(Error::Binding);
            };
            let slot = *ids.get(&id).ok_or(Error::Binding)?;
            let token = token(file, expression.span, false)?;
            borrows.push_back(Place { slot, token });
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
        let mut generated = formats
            .calls
            .iter()
            .map(|op| (op.site.start, op))
            .collect::<BTreeMap<_, _>>();
        for e in syntax.calls {
            if e.span.from_expansion() {
                let outer = site(file, e.span.source_callsite())?;
                let op = generated.remove(&outer.start).ok_or(Error::Operand)?;
                let wait = unit_calls.get(&e.hir_id).copied().unwrap_or(0);
                if op.site != outer
                    || calls
                        .insert(
                            op.path.start,
                            Call {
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
            let (callee, args) = match e.kind {
                E::Call(f, _)
                    if matches!(*types.expr_ty(f).kind(),
                    rustc_middle::ty::FnDef(id,_) if matches!(tcx.def_kind(id),hir::def::DefKind::Ctor(..))) =>
                {
                    syntax.potential.push(e);
                    continue;
                }
                E::Call(f, args) => (f.span, args),
                E::MethodCall(s, _, args, _) => (s.ident.span, args),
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
        if !generated.is_empty() {
            return Err(Error::Operand);
        }
        let mut builds = vec![];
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
            tests: route.tests,
            builds: builds.into(),
            block: outer,
            blocks,
            intervals,
            tail,
            vars,
            slot,
            borrows,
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
