//! The normal path comes from MIR. To place its operations in the
//! source we also need the ends of expressions, the lexical intervals
//! of declarations and statement boundaries that emit no instruction.
//! All points are byte boundaries. A display row alone cannot order
//! a receipt, inner drops and a later operation on that same row.
use super::{Check, Error};
use crate::steps::{
    file::{File, Site},
    history::{Arm, Fork, Label},
    loops::compiler::items,
    lowered,
    paths::Choice,
    written::{Place, Slot, Target},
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

#[derive(Clone, Copy)]
pub(super) struct Receipt {
    pub point: usize,
    pub brace: Option<Site>,
    pub arm_value: Option<Site>,
}

pub(super) struct Store {
    pub target: Target,
    pub receipt: Receipt,
    /// From the final store back to the address selected in the arm.
    pub transfers: Vec<Transfer>,
}

pub(super) enum Transfer {
    Move(Site),
    Reborrow { mutable: bool },
}

pub(super) enum Receiver {
    Assignment(Place),
    Argument { call: Site, index: usize },
}

pub(super) struct Stage {
    pub receiver: Receiver,
    pub choice: Site,
    pub supply: Receipt,
    pub consume: rustc_middle::mir::Location,
}

pub(super) struct Call {
    pub finish: usize,
    pub point: usize,
    pub wait: usize,
}

pub(super) struct Calculation {
    pub site: Site,
    pub target: Option<Target>,
    pub last: Option<usize>,
}

pub(super) struct Mention {
    pub slot: Slot,
    pub subject: Site,
    pub pattern: Site,
}

pub(super) struct Outline {
    pub jump: Option<(rustc_middle::mir::Location, Site)>,
    pub tests: VecDeque<(Choice, Fork)>,
    pub mentions: VecDeque<Mention>,
    pub block: Site,
    pub blocks: Vec<(Site, Vec<Site>)>,
    pub intervals: Vec<Between>,
    pub tail: Option<Receipt>,
    pub vars: Vec<Var>,
    slot: Vec<Option<Slot>>,
    pub builds: VecDeque<super::construction::SiteOfBuild>,
    pub stores: VecDeque<Store>,
    pub stages: BTreeMap<Local, Stage>,
    pub borrows: VecDeque<Place>,
    // Base token to its place and the end of the operand of '*'.
    pub loads: BTreeMap<usize, (Place, usize)>,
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
        if let Some(p) = items::parts(e) {
            // Only the range children are written. The calls to
            // into_iter and next have their own instruction proof.
            match p.head.kind {
                E::Struct(_, fields, _) => {
                    for field in fields {
                        self.visit_expr(field.expr);
                    }
                }
                E::Call(_, args) => {
                    for arg in args {
                        self.visit_expr(arg);
                    }
                }
                _ => (),
            }
            self.branches.push(e);
            self.visit_expr(p.body);
            return;
        }
        // The generated bindings belong to the instruction reader.
        // Keep only the written invocation in the lexical outline.
        if e.span.from_expansion() {
            self.calls.push(e);
            return;
        }
        match e.kind {
            E::If(..) | E::Match(_, _, hir::MatchSource::Normal) => self.branches.push(e),
            E::Loop(_, _, hir::LoopSource::Loop, _) => self.branches.push(e),
            E::Loop(generated, _, hir::LoopSource::While, _) => {
                self.branches.push(e);
                if let Some(hir::Expr {
                    kind: E::If(test, body, _),
                    ..
                }) = generated.expr
                {
                    self.visit_expr(test);
                    self.visit_expr(body);
                }
                return;
            }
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
            E::MethodCall(_, receiver, _, _) => {
                // A written address contributes its own place.
                if !matches!(receiver.kind, E::AddrOf(..)) {
                    self.addresses.push(receiver);
                }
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
    mentions: Vec<(hir::HirId, Site, Site)>,
    selected: HashMap<hir::HirId, Option<&'tcx hir::Expr<'tcx>>>,
    skipped: Vec<Span>,
    jump: Option<(rustc_middle::mir::Location, Site)>,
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
    fn pattern(
        types: &rustc_middle::ty::TypeckResults<'tcx>,
        p: &hir::Pat<'tcx>,
        label: Label,
    ) -> Check<()> {
        use crate::steps::history::Selector;
        use rustc_hir::def::{CtorKind, CtorOf, DefKind};
        let (Label::Case { selector, .. } | Label::Let { selector, .. }) = label else {
            return Err(Error::Choices);
        };
        let hir::PatKind::Expr(e) = p.kind else {
            return if matches!(p.kind, hir::PatKind::Wild) && selector == Selector::Rest {
                Ok(())
            } else {
                Err(Error::Choices)
            };
        };
        match (e.kind, selector) {
            (hir::PatExprKind::Lit { .. }, Selector::Bits(_)) => Ok(()),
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
        file: &File,
        types: &rustc_middle::ty::TypeckResults<'tcx>,
        syntax: &mut Syntax<'tcx>,
        via: &[Choice],
        program: &lowered::Program,
        b: &Body<'tcx>,
        at_head: bool,
    ) -> Check<Self> {
        let mut route = Self {
            jump: transfer(program, b, via, at_head)?,
            ..Self::default()
        };
        // An entry pays only the part between two cuts. Keep the
        // enclosing block and all declarations even when their
        // initializers belong to a different tree.
        if let Some(p) = &program.iteration {
            let outer = syntax.blocks.first().ok_or(Error::Scope)?.span;
            let at = syntax
                .branches
                .iter()
                .find(|e| matches!(e.kind, E::Loop(..)) || items::parts(e).is_some())
                .ok_or(Error::Scope)?
                .span;
            let boundary = if p.items.is_some() {
                at.lo() + BytePos((p.syntax.body.start - p.syntax.expression.start) as u32)
            } else {
                at.lo()
            };
            match selected(&p.syntax, at_head, via)? {
                None => route.skipped.push(outer.with_lo(boundary)),
                Some(arm) => {
                    route.skipped.push(outer.with_hi(boundary));
                    if let Some((_, jump)) = route.jump {
                        if arm != 0 || !p.syntax.in_body(jump.start) {
                            return Err(Error::Choices);
                        }
                        let from = at.lo() + BytePos((jump.end - p.syntax.expression.start) as u32);
                        let until = if p.syntax.continues.contains(&jump) {
                            outer
                        } else {
                            at
                        };
                        route.skipped.push(until.with_lo(from));
                    } else if arm == 0 {
                        route.skipped.push(outer.with_lo(at.hi()));
                    }
                }
            }
        }
        let mut choices = via.iter();
        for e in &syntax.branches {
            if !route.entered(e.span) || matches!(e.kind, E::Loop(_, _, hir::LoopSource::Loop, _)) {
                continue;
            }
            if let Some(parts) = items::parts(e) {
                if !at_head {
                    continue;
                }
                let &edge = choices.next().ok_or(Error::Choices)?;
                let extent = site(file, e.span.source_callsite())?;
                let test = file.original_site(parts.head.span).ok_or(Error::Source)?;
                if edge.test != test || edge.arity != 2 || edge.arm > 1 {
                    return Err(Error::Choices);
                }
                if edge.arm != 0 {
                    route.skipped.push(parts.body.span);
                }
                route.tests.push_back((
                    edge,
                    Fork {
                        extent,
                        test,
                        join: extent.last,
                        arms: vec![
                            Arm {
                                label: Label::Then,
                                body: Some(site(file, parts.body.span)?),
                            },
                            Arm {
                                label: Label::Skip,
                                body: None,
                            },
                        ],
                    },
                ));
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
                if !matches!(arm.pat.kind, hir::PatKind::Wild)
                    || arm.guard.is_some()
                    || !types.expr_ty(e).is_unit()
                    || !types.expr_ty(arm.body).is_unit()
                    || !types.expr_adjustments(input).is_empty()
                {
                    return Err(Error::Choices);
                }
                route.mentions.push((
                    id,
                    site(file, input.span)?,
                    token(file, arm.pat.span, false)?,
                ));
                route.selected.insert(e.hir_id, Some(arm.body));
                continue;
            }
            // A tree can end at the header without testing anything.
            let control = if let E::Loop(generated, _, hir::LoopSource::While, _) = e.kind {
                let E::If(test, body, Some(_)) = generated.expr.ok_or(Error::Choices)?.kind else {
                    return Err(Error::Choices);
                };
                if choices.len() == 0 {
                    route.skipped.push(e.span);
                    continue;
                }
                E::If(test, body, None)
            } else {
                e.kind
            };
            let &c = choices.next().ok_or(Error::Choices)?;
            let mut matching = program.switches.values().filter(|s| s.test == c.test);
            let switch = matching.next().ok_or(Error::Choices)?;
            if matching.next().is_some() {
                return Err(Error::Choices);
            }
            let mut alternatives = vec![];
            let subject = match (control, &switch.matching) {
                (E::If(cond, yes, no), table) => {
                    let (label, input) = match (cond.kind, table) {
                        (E::Let(l), Some(table)) => {
                            let at = site(file, l.pat.span)?;
                            let label = table.accept(at).ok_or(Error::Choices)?;
                            Self::pattern(types, l.pat, label)?;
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
                        let wildcard = matches!(a.pat.kind, hir::PatKind::Wild);
                        let label = table.label(index, at, wildcard).ok_or(Error::Choices)?;
                        Self::pattern(types, a.pat, label)?;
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
            if c.test != test || c.arity != alternatives.len() || c.arm >= alternatives.len() {
                return Err(Error::Choices);
            }
            let mut arms = vec![];
            for (i, (label, body)) in alternatives.into_iter().enumerate() {
                arms.push(Arm {
                    label,
                    body: body
                        .map(|b| site(file, b.span.source_callsite()))
                        .transpose()?,
                });
                if c.arm == i {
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

// A simple let and the return place can receive an inner tail
// directly. A final unit expression permits an edit adding ';' before
// the delivery, so use its enclosing close as the delivery boundary.
fn receipt<'tcx>(
    file: &File,
    route: &Route<'tcx>,
    mut e: &'tcx hir::Expr<'tcx>,
    unit: bool,
    mut brace: Option<Site>,
) -> Check<Receipt> {
    let mut chosen = false;
    while !e.span.from_expansion() {
        if let Some(selected) = route.selected.get(&e.hir_id) {
            let Some(arm) = *selected else {
                let extent = site(file, e.span)?;
                return Ok(Receipt {
                    point: extent.end - 1,
                    brace: Some(extent),
                    arm_value: None,
                });
            };
            // An unbraced match arm has its own delivery point.
            brace = None;
            chosen = true;
            e = arm;
            continue;
        }
        let E::Block(b, _) = e.kind else { break };
        let scope = site(file, b.span)?;
        brace = Some(scope);
        let Some(tail) = b.expr else {
            return Ok(Receipt {
                point: scope.end - 1,
                brace,
                arm_value: None,
            });
        };
        e = tail;
    }
    let leaf = site(file, e.span.source_callsite())?;
    Ok(Receipt {
        point: if unit {
            brace.map_or(leaf.end, |s| s.end - 1)
        } else {
            leaf.end
        },
        brace,
        arm_value: (chosen && !unit).then_some(leaf),
    })
}

// The enclosing syntax locates any transfers after a scope end or
// join. Each must be discharged by a distinct instruction. The
// supplier comes from the actual operand, even for a string literal.
fn address<'tcx>(
    file: &File,
    types: &rustc_middle::ty::TypeckResults<'tcx>,
    route: &Route<'tcx>,
    target: Target,
    mut rhs: &'tcx hir::Expr<'tcx>,
    assignment: Option<Site>,
) -> Check<Store> {
    let mut receipt = receipt(file, route, rhs, false, None)?;
    let mut transfers = Vec::new();
    let mut delay = None;
    if let Some(at) = assignment {
        delay = Some(site(file, rhs.span)?);
        transfers.push(Transfer::Move(at));
    }
    while !rhs.span.from_expansion() {
        let (next, extent) = if let Some(arm) = route.selected.get(&rhs.hir_id) {
            (arm.ok_or(Error::Choices)?, site(file, rhs.span)?)
        } else if let E::Block(b, _) = rhs.kind {
            (b.expr.ok_or(Error::Destination)?, site(file, b.span)?)
        } else {
            break;
        };
        if !types.expr_adjustments(rhs).is_empty() {
            delay.get_or_insert(extent);
            let rustc_middle::ty::Ref(_, _, m) = *types.expr_ty_adjusted(rhs).kind() else {
                return Err(Error::Destination);
            };
            transfers.push(Transfer::Reborrow {
                mutable: m.is_mut(),
            });
        }
        rhs = next;
    }
    if let Some(boundary) = delay {
        receipt.point = boundary.end;
        receipt.brace = Some(boundary);
    }
    Ok(Store {
        target,
        receipt,
        transfers,
    })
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

// Select the construction edge from the actual compiler word.
// At a switch two entries can have the same target in G. Choose
// the original ordinal even if the entire ladder is shared.
fn transfer(
    program: &lowered::Program,
    b: &Body<'_>,
    via: &[Choice],
    at_head: bool,
) -> Check<Option<(rustc_middle::mir::Location, Site)>> {
    use rustc_middle::mir::{BasicBlock, Location, TerminatorKind};
    let Some(p) = program
        .iteration
        .as_ref()
        .filter(|p| at_head && p.syntax.has_jumps())
    else {
        return Ok(None);
    };
    let (rows, _) = program.normal.entries().nth(1).ok_or(Error::Choices)?;
    let row = rows.iter().find(|r| r.via == via).ok_or(Error::Choices)?;
    let mut jump = None;
    let mut direct = false;
    for &index in &row.value {
        let block = BasicBlock::from_usize(index);
        let term = b.terminator_loc(block);
        for statement_index in 0..=term.statement_index {
            let loc = Location {
                block,
                statement_index,
            };
            let mut ordinal = 0;
            if loc == term {
                if let TerminatorKind::SwitchInt { targets, .. } = &b[block].terminator().kind {
                    let switch = program.switches.get(&block).ok_or(Error::Choices)?;
                    let choice = via
                        .iter()
                        .find(|c| c.test == switch.test)
                        .ok_or(Error::Choices)?;
                    ordinal = switch.ordinal(targets, *choice).ok_or(Error::Choices)?;
                }
            }
            let edge = (loc, ordinal);
            for site in p.jumps.get(&loc).into_iter().chain(p.continues.get(&edge)) {
                if jump.replace((loc, *site)).is_some() {
                    return Err(Error::Choices);
                }
            }
            if p.direct(edge) {
                if direct || !jump.is_some_and(|(_, site)| p.syntax.continues.contains(&site)) {
                    return Err(Error::Choices);
                }
                direct = true;
            }
        }
    }
    if direct != jump.is_some_and(|(_, site)| p.syntax.continues.contains(&site)) {
        return Err(Error::Choices);
    }
    Ok(jump)
}

fn selected(
    s: &crate::steps::loops::Syntax,
    at_head: bool,
    via: &[Choice],
) -> Check<Option<usize>> {
    if !at_head {
        return Ok(None);
    }
    let Some(test) = s.test else {
        return Ok(Some(0));
    };
    via.iter()
        .find(|c| c.test == test)
        .map(|c| Some(c.arm))
        .ok_or(Error::Choices)
}

impl Outline {
    pub fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        file: &File,
        def: LocalDefId,
        b: &Body<'tcx>,
        program: &lowered::Program,
        via: &[Choice],
        at_head: bool,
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
        let mut route = Route::read(file, types, &mut syntax, via, program, b, at_head)?;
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
                    &route,
                    e,
                    b.return_ty().is_unit(),
                    returned.is_none().then_some(outer),
                )
            })
            .transpose()?;

        let mut intervals = vec![];
        let mut discards = vec![];
        let mut match_statements = BTreeMap::new();
        let mut detached = BTreeMap::new();
        let mut unit_tails = HashMap::new();
        let mut declarations = BTreeMap::new();
        for param in body.params {
            let name = token(file, param.pat.span, false)?;
            declarations.insert(
                name.start,
                (param.pat, site(file, param.span)?, outer, None),
            );
        }
        let item = program.iteration.as_ref().and_then(|p| p.items.as_ref());
        if let Some(it) = item {
            let parts = syntax
                .branches
                .iter()
                .find_map(|e| items::parts(e))
                .ok_or(Error::Binding)?;
            let name = token(file, parts.item.span, false)?;
            if name != token(file, b.local_decls[it.binding].source_info.span, false)?
                || declarations
                    .insert(
                        name.start,
                        (
                            parts.item,
                            site(file, parts.item.span)?,
                            site(file, parts.body.span)?,
                            None,
                        ),
                    )
                    .is_some()
            {
                return Err(Error::Binding);
            }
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
                            && matches!(
                                e.kind,
                                E::If(..) | E::Match(..) | E::Block(..) | E::Loop(..)
                            )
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
                    S::Let(l) if matches!(l.pat.kind, hir::PatKind::Wild) => {
                        if entered && route.entered(l.span) {
                            let operand = l.init.ok_or(Error::Source)?;
                            let E::Path(ref q) = operand.kind else {
                                return Err(Error::Choices);
                            };
                            let Res::Local(id) = types.qpath_res(q, operand.hir_id) else {
                                return Err(Error::Binding);
                            };
                            if !types.expr_adjustments(operand).is_empty()
                                || l.els.is_some()
                                || l.ty.is_some()
                            {
                                return Err(Error::Choices);
                            }
                            route.mentions.push((
                                id,
                                site(file, operand.span)?,
                                token(file, l.pat.span, false)?,
                            ));
                        }
                    }
                    S::Let(l) => {
                        let name = token(file, l.pat.span, false)?;
                        declarations.insert(name.start, (l.pat, next, scope, l.init));
                    }
                    S::Semi(e) | S::Expr(e)
                        if entered
                            && route.entered(e.span)
                            && super::tracked_result(types.expr_ty(e)) =>
                    {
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
                    intervals.push(Between { start, row, next });
                }
            }
        }
        if let Some(p) = &program.iteration {
            let s = &p.syntax;
            // The test can contain a block with declarations and
            // real statement breaks. Both arms execute it.
            let in_test = |start, end| {
                s.test
                    .is_some_and(|test| test.start <= start && end <= test.end)
            };
            // The outer close belongs to the leaf reaching Return.
            // Its leading interval belongs to the incoming tree.
            match selected(s, at_head, via)? {
                None => {
                    blocks.retain(|(b, _)| b.end <= s.expression.start);
                    intervals.retain(|g| g.next.start <= s.statement.start);
                }
                Some(0) if route.jump.is_some() => {
                    let (_, jump) = route.jump.unwrap();
                    let resumes = s.breaks.contains(&jump);
                    // A jump still enters and closes the surrounding
                    // frames. Only the reached statements are paid.
                    blocks.retain_mut(|(b, stmts)| {
                        if s.in_body(b.start) {
                            stmts.retain(|item| item.start <= jump.start);
                            return b.start < jump.start;
                        }
                        in_test(b.start, b.end)
                            || resumes && (*b == outer || b.start >= s.expression.end)
                    });
                    intervals.retain(|g| {
                        in_test(g.start, g.next.end)
                            || (s.in_body(g.start) && g.next.start <= jump.start)
                            || resumes && g.start >= s.expression.end
                    });
                    discards
                        .retain(|d| d.start < jump.start || resumes && d.start >= s.expression.end);
                }
                Some(0) => {
                    blocks.retain(|(b, _)| {
                        in_test(b.start, b.end) || (s.body.start <= b.start && b.end <= s.body.end)
                    });
                    intervals.retain(|g| {
                        in_test(g.start, g.next.end)
                            || (g.start > s.body.start && g.next.start < s.body.end)
                    });
                }
                Some(1) => {
                    blocks.retain(|(b, _)| {
                        in_test(b.start, b.end) || *b == outer || b.start >= s.expression.end
                    });
                    intervals
                        .retain(|g| in_test(g.start, g.next.end) || g.start >= s.expression.end)
                }
                _ => return Err(Error::Choices),
            }
        }
        intervals.sort_by_key(|g| g.start);
        discards.sort_by_key(|s| s.end);

        let mut roots = vec![];
        for debug in &b.var_debug_info {
            let VarDebugInfoContents::Place(p) = debug.value else {
                return Err(Error::Binding);
            };
            if formats.bindings.contains(&p.local) || item.is_some_and(|it| it.iterator == p.local)
            {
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
            let is_item = item.is_some_and(|it| it.binding == local);
            let entered = if is_item {
                at_head
                    && via.iter().any(|edge| {
                        edge.arm == 0
                            && Some(edge.test)
                                == program.iteration.as_ref().and_then(|p| p.syntax.test)
                    })
            } else {
                route.entered(pat.span)
            };
            if let Some(rhs) = init.filter(|_| entered) {
                let target = Target::direct(Place { slot: index, token });
                stores.push(if kind.is_reference() {
                    address(file, types, &route, target, rhs, None)?
                } else {
                    Store {
                        target,
                        transfers: vec![],
                        receipt: receipt(file, &route, rhs, kind == Kind::UNIT, None)?,
                    }
                });
            }
            let uninitialized = index >= b.arg_count && init.is_none() && !is_item;
            vars.push(Var {
                name: name.to_string(),
                token,
                kind: kind.clone(),
                mutable: d.mutability.is_mut(),
                declared,
                scope,
                entered: entered
                    || (scope == outer
                        && program
                            .iteration
                            .as_ref()
                            .is_some_and(|p| token.start < p.syntax.expression.start && at_head)),
                uninitialized,
                local,
                initializer_close: match init.map(|e| &e.kind) {
                    Some(E::If(..) | E::Match(..)) if kind.is_reference() => {
                        Some(site(file, init.ok_or(Error::Source)?.span)?.last)
                    }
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
            places.insert(address.hir_id);
            borrows.push_back(place(address)?.place);
        }
        let mut updates = HashMap::new();
        let mut direct = HashMap::new();
        let mut choices = vec![];
        for e in syntax.assignments {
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
            if let E::Assign(_, rhs, _) = e.kind {
                if route.selected.contains_key(&rhs.hir_id) {
                    if target.through {
                        return Err(Error::Destination);
                    }
                    let place = target.place;
                    let slot = place.slot;
                    if vars[slot].kind.is_reference() {
                        // Even for a replacement the RHS crosses
                        // the join in its own private operand. Check
                        // its whole transfer chain at this store.
                        stores.push(address(
                            file,
                            types,
                            &route,
                            target,
                            rhs,
                            Some(site(file, e.span)?),
                        )?);
                        continue;
                    }
                    choices.push(Assignment {
                        local: vars[slot].local,
                        target: place,
                        install: site(
                            file,
                            if vars[slot].kind.needs_drop() {
                                left.span
                            } else {
                                e.span
                            },
                        )?,
                        choice: site(file, rhs.span)?,
                        supply: receipt(file, &route, rhs, false, None)?,
                    });
                }
            }
            stores.push(Store {
                target,
                transfers: vec![],
                receipt: Receipt {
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
            let row = site(file, operand.span)?.last;
            if loads.insert(source.token.start, (source, row)).is_some() {
                return Err(Error::Operand);
            }
        }
        // Inside-out on equal ends, even when the left tokens are
        // written in the reverse order of their actual writes.
        stores.sort_by_key(|s| (s.receipt.point, Reverse(s.target.place.token.start)));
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
                if calls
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
            let (callee, args, finish) = match e.kind {
                E::Call(f, _)
                    if matches!(*types.expr_ty(f).kind(),
                    rustc_middle::ty::FnDef(id,_) if matches!(tcx.def_kind(id),hir::def::DefKind::Ctor(..))) =>
                {
                    syntax.potential.push(e);
                    continue;
                }
                E::Call(f, args) => (f.span, args, free_call_end(file, e.span, f.span)?),
                // Rustc retains a separate span from the name of the
                // method through the closing ')' of its arguments.
                E::MethodCall(s, _, args, inputs) => (s.ident.span, args, site(file, inputs)?.last),
                _ => return Err(Error::Operand),
            };
            let mut wait = unit_tails.get(&e.hir_id).copied().unwrap_or(0);
            let path = token(file, callee, true)?;
            for (index, arg) in args.iter().enumerate() {
                if route.selected.contains_key(&arg.hir_id) {
                    if !matches!(e.kind, E::Call(..))
                        || args.iter().any(|a| types.expr_ty_adjusted(a).is_ref())
                    {
                        return Err(Error::Operand);
                    }
                    arguments.push(Argument {
                        call: path,
                        index,
                        choice: site(file, arg.span)?,
                        supply: receipt(file, &route, arg, false, None)?,
                    });
                }
                if let E::Block(b, _) = arg.kind {
                    if arg.span.from_expansion() {
                        continue;
                    }
                    wait = wait.max(site(file, b.span)?.last);
                }
            }
            let outer = site(file, e.span)?;
            // The enum becomes available at the last argument
            // delimiter. The switch has its own, later, date.
            if types.expr_ty(e).is_adt() && route.tests.iter().any(|(_, f)| f.test == outer) {
                wait = wait.max(finish);
            }
            let point = outer.end;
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
        if !generated.is_empty() || !vectors.is_empty() {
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
        route.mentions.sort_by_key(|(_, site, _)| site.start);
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
            jump: route.jump,
            tests: route.tests,
            mentions,
            builds: builds.into(),
            block: outer,
            blocks,
            intervals,
            tail,
            vars,
            borrows,
            loads,
            stores: stores.into(),
            stages: stages(file, b, program, &slot, choices, arguments)?,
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

    pub fn named(&self, local: Local) -> Option<Slot> {
        self.slot[local.index()]
    }
}

struct Assignment {
    local: Local,
    target: Place,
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
fn stages(
    file: &File,
    b: &Body<'_>,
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
    for assignment in &choices {
        let s = assignment.install;
        let key = (assignment.local, s.start, s.end);
        if sites.insert(key, assignment).is_some() {
            return Err(Error::Destination);
        }
    }
    let mut by_call = BTreeMap::new();
    for a in &arguments {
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
            let Some(dst) = pair.0.as_local() else {
                continue;
            };
            if slots[dst.index()].is_none() {
                continue;
            }
            let Some(at) = file.original_site(s.source_info.span) else {
                continue;
            };
            let Some(a) = sites.get(&(dst, at.start, at.end)) else {
                continue;
            };
            let Rvalue::Use(Operand::Move(p)) = &pair.1 else {
                return Err(Error::Destination);
            };
            let src = p.as_local().ok_or(Error::Destination)?;
            if slots[src.index()].is_some()
                || src == rustc_middle::mir::RETURN_PLACE
                || b.local_decls[src].ty != b.local_decls[dst].ty
                || !seen.insert(a.target.token.start)
            {
                return Err(Error::Destination);
            }
            let stage = Stage {
                receiver: Receiver::Assignment(a.target),
                choice: a.choice,
                supply: a.supply,
                consume: Location {
                    block,
                    statement_index,
                },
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
                let Some(a) = by_call.get(&(call.start, index)) else {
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
    if stages.len() != choices.len() + arguments.len() {
        return Err(Error::Destination);
    }
    Ok(stages)
}
