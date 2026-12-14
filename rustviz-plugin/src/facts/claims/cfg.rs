//! Freeze borrowck locations and scalar transfer functions before tcx expires.
use super::*;
use rustc_middle::{
    mir::{
        self,
        visit::{NonMutatingUseContext as Read, PlaceContext, Visitor},
        Operand, Rvalue, StatementKind as St, TerminatorKind as Term,
    },
    ty::{self, TyCtxt},
};
use std::{collections::BTreeMap, sync::Arc};
use BranchValue::*;

/// Cheap to retain with support for later partition intersections.
#[derive(Clone, Debug)]
pub struct Cfg(pub(super) Arc<Graph>);
#[derive(Debug)]
pub(super) struct Graph {
    pub blocks: Vec<Block>,
    pub loops: BTreeMap<LoopId, BTreeSet<BasicBlock>>,
    pub tracked: BTreeSet<Local>,
    pub runtime: bool,
    pub tags: BTreeMap<Local, Arc<[u128]>>,
    pub projected: Vec<Arc<[u128]>>,
    pub bounds: BTreeMap<BasicBlock, Bound>,
    pub empty: bool,
    pub captured: BTreeSet<Local>,
    pub cache: solver::PrefixCache,
}
#[derive(Debug)]
pub(super) struct Block {
    pub steps: Arc<[Effect]>,
    pub exits: Vec<(BranchValue, BasicBlock)>,
    pub returns: bool,
    /// A finished path, with no AfterNormal observation.
    pub diverges: bool,
    /// Assert has a normal successor as well as a possible panic.
    pub assertion: Option<(Input, bool)>,
    pub guard: Option<GuardSource>,
    pub call: bool,
    pub switch: Option<Input>,
    pub cases: Vec<u128>,
    /// Switch dependencies still observable at entry, before a kill.
    pub live: BTreeSet<Local>,
}
#[derive(Debug)]
pub(super) enum GuardSource {
    Pattern,
    Argument { name: String, hidden: BTreeSet<Location> },
}

// Only direct parameter tests can supply a variable name. Follow rustc's
// lexical scopes, including nested blocks whose bindings have gone out of
// scope by the time the switch runs. Usually there is no shadow at all.
fn argument_guard(body: &mir::Body<'_>, arg: Local) -> Option<GuardSource> {
    let mut bindings = body.var_debug_info.iter().filter(|v| {
        matches!(v.value, mir::VarDebugInfoContents::Place(p) if p.as_local() == Some(arg))
    });
    let binding = bindings.next()?;
    if bindings.next().is_some() || binding.source_info.scope != mir::OUTERMOST_SOURCE_SCOPE {
        return None;
    }
    let shadows: Vec<_> = body.var_debug_info.iter()
        .filter(|v| v.name == binding.name && !std::ptr::eq(*v, binding))
        .map(|v| v.source_info.scope)
        .collect();
    let mut hidden = BTreeSet::new();
    if !shadows.is_empty() {
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for statement_index in 0..=data.statements.len() {
                let at = Location { block, statement_index };
                let scope = body.source_info(at).scope;
                if std::iter::successors(Some(scope), |&s| body.source_scopes[s].parent_scope)
                    .any(|s| shadows.contains(&s))
                {
                    hidden.insert(at);
                }
            }
        }
    }
    Some(GuardSource::Argument { name: binding.name.to_string(), hidden })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(super) enum Input {
    Scalar(Local),
    Tag(Local),
    Projected(usize),
    Literal(u128),
}
#[derive(Debug, Default)]
pub(super) struct Effect {
    pub kill: Vec<Local>,
    pub assign: Option<(Local, Input)>,
    pub compare: Option<(Local, Comparison)>,
}

/// Compare in the actual integer width. Evaluate before the instruction
/// kills its moved operands. Unknown wide values need no enumeration.
#[derive(Debug)]
pub(super) struct Comparison {
    pub src: Input,
    op: mir::BinOp,
    sign: u128,
    bits: u128,
    reverse: bool,
}
impl Comparison {
    fn new<'a>(op: mir::BinOp, pair: &(Operand<'a>, Operand<'a>)) -> Option<Self> {
        use mir::BinOp::*;
        if !matches!(op, Eq | Ne | Lt | Le | Gt | Ge) {
            return None;
        }
        let (place, c, reverse) = match pair {
            (x, Operand::Constant(c)) => (input(x)?, c, false),
            (Operand::Constant(c), x) => (input(x)?, c, true),
            _ => return None,
        };
        let ty = c.const_.ty();
        if !ty.is_integral() {
            return None;
        }
        let value = c.const_.try_to_scalar_int()?;
        let sign = if ty.is_signed() { 1 << (value.size().bits() - 1) } else { 0 };
        Some(Self { src: place, op, sign, bits: value.to_bits(value.size()), reverse })
    }
    pub fn test(&self, n: u128) -> bool {
        use mir::BinOp::*;
        let (a, b) = (n ^ self.sign, self.bits ^ self.sign);
        let (a, b) = if self.reverse { (b, a) } else { (a, b) };
        match self.op {
            Eq => a == b,
            Ne => a != b,
            Lt => a < b,
            Le => a <= b,
            Gt => a > b,
            Ge => a >= b,
            _ => unreachable!(),
        }
    }
}
impl<'tcx> Visitor<'tcx> for Effect {
    fn visit_place(&mut self, p: &mir::Place<'tcx>, cx: PlaceContext, at: Location) {
        if matches!(cx, PlaceContext::MutatingUse(_) | PlaceContext::NonMutatingUse(Read::Move)) {
            self.kill.push(p.local)
        }
        self.super_place(p, cx, at)
    }
}
fn input(op: &Operand<'_>) -> Option<Input> {
    match op {
        Operand::Constant(c) => {
            // An enum constant's scalar representation may be a niche.
            // Only an explicit variant construction gives us its tag.
            let ty = c.const_.ty();
            if !(ty.is_integral() || ty.is_bool() || ty.is_char()) {
                return None;
            }
            let i = c.const_.try_to_scalar_int()?;
            Some(Input::Literal(i.to_bits(i.size())))
        }
        _ => op.place()?.as_local().map(Input::Scalar),
    }
}
/// A range pattern lowers to an ordered comparison immediately followed
/// by a boolean switch. Normalize to (bits XOR sign) < limit.
#[derive(Debug)]
pub(super) struct Bound {
    pub operand: Input,
    pub sign: u128,
    pub limit: u128,
    pub less: bool,
}
fn bound<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &mir::Body<'tcx>,
    bb: BasicBlock,
    flag: Local,
    scalar: &mut impl FnMut(mir::Place<'tcx>) -> Option<Input>,
) -> Option<Bound> {
    use mir::BinOp::*;
    let St::Assign(pair) = &body[bb].statements.last()?.kind else {
        return None;
    };
    if pair.0.as_local() != Some(flag) {
        return None;
    }
    let Rvalue::BinaryOp(op, args) = &pair.1 else {
        return None;
    };
    let (place, value, reverse) = match (&args.0, &args.1) {
        (Operand::Copy(p), c) => (*p, input(c)?, false),
        (c, Operand::Copy(p)) => (*p, input(c)?, true),
        _ => return None,
    };
    let Input::Literal(n) = value else {
        return None;
    };
    let sign = match place.ty(&body.local_decls, tcx).ty.kind() {
        ty::Int(ty::IntTy::I8) => 128,
        ty::Uint(ty::UintTy::U8) | ty::Char => 0,
        _ => return None,
    };
    let (less, inclusive) = match (op, reverse) {
        (Lt, false) | (Gt, true) => (true, false),
        (Le, false) | (Ge, true) => (true, true),
        (Gt, false) | (Lt, true) => (false, true),
        (Ge, false) | (Le, true) => (false, false),
        _ => return None,
    };
    Some(Bound { operand: scalar(place)?, sign, limit: (n ^ sign) + u128::from(inclusive), less })
}

/// Freeze the possible non-normal Runtime finish for both the finite
/// continuation index and the monitor product. Assert feasibility is
/// checked against the incoming values in KnownConsts::can_exit_at.
fn runtime_exit(term: &Term<'_>, returns_never: bool) -> bool {
    use mir::UnwindAction::{Cleanup, Continue, Terminate, Unreachable};
    match term {
        Term::Call { target: None, .. } => true,
        Term::InlineAsm { options, .. } if options.contains(rustc_ast::InlineAsmOptions::NORETURN) => true,
        Term::TailCall { .. } => returns_never,
        Term::Call { unwind, .. }
        | Term::Drop { unwind, .. }
        | Term::Assert { unwind, .. }
        | Term::InlineAsm { unwind, .. }
        | Term::FalseUnwind { unwind, .. } => match unwind {
            Cleanup(_) | Terminate(_) | Continue => true,
            Unreachable => false,
        },
        Term::Goto { .. }
        | Term::SwitchInt { .. }
        | Term::UnwindResume
        | Term::UnwindTerminate(_)
        | Term::Return
        | Term::Unreachable
        | Term::Yield { .. }
        | Term::CoroutineDrop
        | Term::FalseEdge { .. } => false,
    }
}

/// The switch operand and its whole-local copy/discriminant sources form a
/// finite typed universe. No bit reinterpretation, casts or arithmetic.
pub(crate) fn freeze<'tcx>(tcx: TyCtxt<'tcx>, body: &mir::Body<'tcx>) -> [Option<Cfg>; 4] {
    let env = body.typing_env(tcx);
    // Borrowck locals contain inference regions. They are irrelevant
    // to inhabitedness and cannot enter a stable-hashed rustc query.
    let variants = |t: ty::Ty<'tcx>| -> Option<Arc<[u128]>> {
        let ty::Adt(def, args) = *tcx.erase_and_anonymize_regions(t).kind() else {
            return None;
        };
        if !def.is_enum() {
            return None;
        }
        Some(
            def.discriminants(tcx)
                .filter(|(v, _)| {
                    def.variant(*v).inhabited_predicate(tcx, def).instantiate(tcx, args).apply_ignore_module(tcx, env)
                })
                .map(|(_, d)| d.val)
                .collect(),
        )
    };
    let mut projected = vec![];
    // Intern exact MIR places only for adjacent range comparisons. No
    // projected identity enters the copy or discriminant equivalence classes.
    let mut fields = std::collections::HashMap::new();
    let bytes: Arc<[u128]> = (0..=255).collect();
    let mut char_fields = vec![];
    let mut excluded = BTreeSet::new();
    let mut bounds = BTreeMap::new();
    // One representative per equivalence class of char tests. Split
    // at both ends of singleton cases and skip the surrogate gap.
    let mut chars = BTreeSet::from([0u128, 0xe000]);
    let mut tracked = BTreeSet::new();
    // A captured binding can be read in another body, even through a
    // closure passed to a callee. Follow the compiler's capture operands
    // through their preparation temporaries. Stop at the binding root.
    let mut captures = vec![];
    let mut sources = BTreeMap::<Local, Vec<Local>>::new();
    // Only uniquely defined copies of an argument or discriminant can
    // supply a named guard. In particular a call destination is opaque.
    let mut origins = BTreeMap::new();
    for arg in body.args_iter() {
        origins.insert(arg, Some(Input::Scalar(arg)));
    }
    let mut blocks = [vec![], vec![]];
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        let mut steps = vec![];
        for (statement_index, st) in data.statements.iter().enumerate() {
            let mut effect = Effect::default();
            effect.visit_statement(st, Location { block: bb, statement_index });
            match &st.kind {
                St::StorageDead(l) | St::StorageLive(l) => effect.kill.push(*l),
                St::Assign(a) => {
                    if let Rvalue::Aggregate(kind, args) = &a.1 {
                        use mir::AggregateKind::{Closure, Coroutine, CoroutineClosure};
                        if matches!(**kind, Closure(..) | Coroutine(..) | CoroutineClosure(..)) {
                            captures.extend(args.iter().filter_map(|op| op.place().map(|p| p.local)));
                        }
                    }
                    if let Some(dst) = a.0.as_local().filter(|&l| !body.local_decls[l].is_user_variable()) {
                        let src = match &a.1 {
                            Rvalue::Use(op) => op.place(),
                            Rvalue::Ref(_, _, p) => Some(*p),
                            _ => None,
                        };
                        if let Some(src) = src {
                            sources.entry(dst).or_default().push(src.local);
                        }
                    }
                    let val = match &a.1 {
                        Rvalue::Ref(_, mir::BorrowKind::Mut { .. }, p) | Rvalue::RawPtr(_, p) => {
                            excluded.insert(p.local);
                            None
                        }
                        Rvalue::Discriminant(p) => p.as_local().map(Input::Tag).or_else(|| {
                            // A projected load has a type but no reusable local identity.
                            projected.push(variants(p.ty(&body.local_decls, tcx).ty)?);
                            Some(Input::Projected(projected.len() - 1))
                        }),
                        Rvalue::Use(op) => input(op),
                        Rvalue::BinaryOp(op, pair) => {
                            effect.compare = a.0.as_local().zip(Comparison::new(*op, pair));
                            None
                        }
                        Rvalue::Aggregate(k, _) => match **k {
                            mir::AggregateKind::Adt(id, v, ..) if tcx.adt_def(id).is_enum() => {
                                Some(Input::Literal(tcx.adt_def(id).discriminant_for_variant(tcx, v).val))
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(dst) = a.0.as_local() {
                        origins.entry(dst).and_modify(|v| *v = None).or_insert(val);
                    }
                    effect.assign = a.0.as_local().zip(val);
                }
                _ => {}
            }
            steps.push(effect)
        }
        let term = data.terminator();
        let mut effect = Effect::default();
        effect.visit_terminator(term, body.terminator_loc(bb));
        match &term.kind {
            Term::Call { destination, .. } => { origins.insert(destination.local, None); }
            Term::InlineAsm { .. } => {
                for &l in &effect.kill { origins.insert(l, None); }
            }
            _ => {}
        }
        steps.push(effect);
        let steps: Arc<[Effect]> = steps.into();
        let mut switch = None;
        let assertion = match &term.kind {
            Term::Assert { cond, expected, .. } => input(cond).map(|v| (v, *expected)),
            _ => None,
        };
        if let Some((Input::Scalar(l), _)) = assertion {
            tracked.insert(l);
        }
        let edges: Vec<_> = match &term.kind {
            Term::SwitchInt { discr, targets } => {
                let mut scalar = |p: mir::Place<'tcx>| {
                    if let Some(l) = p.as_local() {
                        return Some(Input::Scalar(l));
                    }
                    let domain = match p.ty(&body.local_decls, tcx).ty.kind() {
                        ty::Bool => Arc::from([0, 1]),
                        ty::Uint(ty::UintTy::U8) | ty::Int(ty::IntTy::I8) => bytes.clone(),
                        ty::Char => Arc::from([]), // filled after collecting all split points
                        _ => return None,
                    };
                    Some(Input::Projected(*fields.entry(p).or_insert_with(|| {
                        if domain.is_empty() {
                            char_fields.push(projected.len());
                        }
                        projected.push(domain);
                        projected.len() - 1
                    })))
                };
                switch = input(discr).or_else(|| scalar(discr.place()?));
                if discr.ty(&body.local_decls, tcx).is_char() {
                    for (v, _) in targets.iter() {
                        chars.extend([v, v + 1]);
                    }
                }
                if let Some(Input::Scalar(l)) = switch {
                    tracked.insert(l);
                    if let Some(test) = bound(tcx, body, bb, l, &mut scalar) {
                        if let Input::Scalar(local) = test.operand {
                            tracked.insert(local);
                        }
                        // Redundant byte split points are harmless.
                        chars.insert(test.limit);
                        bounds.insert(bb, test);
                    }
                }
                targets.iter().map(|(v, b)| (Case(v), b)).chain([(Otherwise, targets.otherwise())]).collect()
            }
            Term::FalseEdge { real_target, imaginary_target } => {
                vec![(Real, *real_target), (Imaginary, *imaginary_target)]
            }
            _ => term
                .successors()
                .enumerate()
                .map(|(i, b)| {
                    let value = match term.kind {
                        Term::Drop { drop: Some(d), .. } | Term::Yield { drop: Some(d), .. } if d == b => CoroutineDrop,
                        _ if body[b].is_cleanup && !data.is_cleanup => Unwind,
                        Term::InlineAsm { ref targets, .. } if targets.len() > 1 => Asm(i as u32),
                        _ => Normal,
                    };
                    (value, b)
                })
                .collect(),
        };
        for (i, graph) in blocks.iter_mut().enumerate() {
            let exits = edges
                .iter()
                .copied()
                .filter(|&(v, b)| {
                    i == 1 || (v != Imaginary && !body[b].is_cleanup && !super::super::rows::is_unreachable(body, b))
                })
                .collect();
            let cases = edges.iter().filter_map(|(v, _)| if let Case(x) = v { Some(*x) } else { None }).collect();
            graph.push(Block {
                returns: matches!(term.kind, Term::Return)
                    || matches!(term.kind, Term::TailCall { .. }) && !tcx.erase_and_anonymize_regions(body.return_ty()).is_privately_uninhabited(tcx, env),
                diverges: i == 0 && runtime_exit(&term.kind, body.return_ty().is_never()),
                assertion: if i == 0 { assertion } else { None },
                guard: None,
                call: matches!(term.kind, Term::Call { .. }),
                steps: steps.clone(),
                exits,
                switch,
                cases,
                live: BTreeSet::new(),
            });
        }
    }
    let mut captured = BTreeSet::new();
    while let Some(l) = captures.pop() {
        if captured.insert(l) {
            captures.extend(sources.remove(&l).unwrap_or_default());
        }
    }
    for (i, block) in blocks[0].iter_mut().enumerate() {
        // A typed range test actually constrained by the model is also
        // usable. A general integer comparison is only folded for exact
        // inputs, in which case there is no choice to name.
        let Some(Input::Scalar(flag)) = block.switch else { continue };
        let mut src = bounds.get(&BasicBlock::from_usize(i))
            .map_or(Input::Scalar(flag), |test| test.operand);
        // A projection read directly by a switch is opaque. Projected
        // inputs below come from a discriminant or a modeled range test.
        for _ in 0..=origins.len() {
            match src {
                Input::Scalar(l) if !excluded.contains(&l) => {
                    let Some(&Some(next)) = origins.get(&l) else { break };
                    if next == src {
                        if l.index() <= body.arg_count && l.index() != 0 {
                            block.guard = argument_guard(body, l);
                        }
                        break;
                    }
                    // A copy through another binding preserves value,
                    // not identity (even for `let flag = flag;`).
                    if body.local_decls[l].is_user_variable() {
                        break;
                    }
                    src = next;
                }
                Input::Tag(_) | Input::Projected(_) => {
                    block.guard = Some(GuardSource::Pattern);
                    break;
                }
                _ => break,
            }
        }
    }
    loop {
        let n = tracked.len();
        for step in blocks[0].iter().flat_map(|b| b.steps.iter()) {
            if let Some((dst, Comparison { src: Input::Scalar(src), .. })) = &step.compare {
                if tracked.contains(dst) {
                    tracked.insert(*src);
                }
            }
            if let Some((dst, Input::Tag(src) | Input::Scalar(src))) = step.assign {
                if tracked.contains(&dst) {
                    tracked.insert(src);
                }
            }
        }
        if n == tracked.len() {
            break;
        }
    }
    // Alias exclusion prevents identity tracking, not type validity.
    let empty = body
        .args_iter()
        .any(|l| tcx.erase_and_anonymize_regions(body.local_decls[l].ty).is_privately_uninhabited(tcx, env));
    let scalars: Arc<[u128]> = chars.into_iter().filter(|&n| char::from_u32(n as u32).is_some()).collect();
    for i in char_fields {
        projected[i] = scalars.clone();
    }
    let tags = tracked
        .iter()
        .filter_map(|&l| {
            let domain = match *body.local_decls[l].ty.kind() {
                ty::Bool => Arc::from([0, 1]),
                ty::Uint(ty::UintTy::U8) | ty::Int(ty::IntTy::I8) => bytes.clone(),
                ty::Char => scalars.clone(),
                _ => variants(body.local_decls[l].ty)?,
            };
            Some((l, domain))
        })
        .collect();
    tracked.retain(|l| !excluded.contains(l));
    let [mut runtime, borrowck] = blocks;
    // Compute backwards through copies as well as around loops. The
    // switch reads its operand before a move kills it.
    loop {
        let mut changed = false;
        for i in (0..runtime.len()).rev() {
            let b = &runtime[i];
            let mut live: BTreeSet<_> =
                b.exits.iter().flat_map(|(_, t)| runtime[t.index()].live.iter().copied()).collect();
            if let Some(Bound { operand: Input::Scalar(l), .. }) = bounds.get(&BasicBlock::from_usize(i)) {
                live.insert(*l);
            }
            for (j, e) in b.steps.iter().enumerate().rev() {
                let source = e.assign.and_then(|(dst, v)| live.contains(&dst).then_some(v))
                    .or_else(|| e.compare.as_ref().and_then(|(dst, test)| live.contains(dst).then_some(test.src)));
                for k in &e.kill {
                    live.remove(k);
                }
                let input = if j + 1 == b.steps.len() { b.switch.or(b.assertion.map(|a| a.0)) } else { source };
                if let Some(Input::Scalar(l) | Input::Tag(l)) = input {
                    if tracked.contains(&l) {
                        live.insert(l);
                    }
                }
            }
            if live != b.live {
                runtime[i].live = live;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let graph = |blocks: Vec<Block>, tracked, runtime, tags, bounds, projected| {
        Some(Cfg(Arc::new(Graph {
            loops: natural_loops(&blocks),
            blocks,
            tags,
            tracked,
            runtime,
            bounds,
            projected,
            empty: runtime && empty,
            captured: captured.clone(),
            cache: Default::default(),
        })))
    };
    [
        graph(runtime, tracked, true, tags, bounds, projected),
        graph(borrowck, BTreeSet::new(), false, Default::default(), Default::default(), vec![]),
        None,
        None,
    ]
}
/// Reverse closure from DFS backedges. With a second entry this reaches
/// START_BLOCK without passing the header, so we cannot assign visits.
fn natural_loops(blocks: &[Block]) -> BTreeMap<LoopId, BTreeSet<BasicBlock>> {
    let mut preds = vec![vec![]; blocks.len()];
    let mut state = vec![0; blocks.len()];
    let mut stack = vec![(mir::START_BLOCK, false)];
    let mut back = vec![];
    while let Some((b, leave)) = stack.pop() {
        if leave {
            state[b.index()] = 2;
            continue;
        }
        if state[b.index()] != 0 {
            continue;
        }
        state[b.index()] = 1;
        stack.push((b, true));
        for &(_, t) in &blocks[b.index()].exits {
            preds[t.index()].push(b);
            if state[t.index()] == 1 {
                back.push((b, t))
            } else if state[t.index()] == 0 {
                stack.push((t, false))
            }
        }
    }
    let mut loops = BTreeMap::new();
    for (tail, h) in back {
        let set = loops.entry(LoopId(h)).or_insert_with(|| BTreeSet::from([h]));
        let mut work = vec![tail];
        while let Some(b) = work.pop() {
            if set.insert(b) {
                work.extend(preds[b.index()].iter().copied())
            }
        }
    }
    loops
}
impl Graph {
    pub fn reducible(&self) -> bool {
        self.loops.iter().all(|(lp, members)| lp.0 == mir::START_BLOCK || !members.contains(&mir::START_BLOCK))
    }
    pub fn inner(&self, b: BasicBlock) -> Option<LoopId> {
        self.loops.iter().filter(|(_, s)| s.contains(&b)).min_by_key(|(_, s)| s.len()).map(|(l, _)| *l)
    }
    pub fn block(&self, l: Location) -> &Block {
        &self.blocks[l.block.index()]
    }
    pub fn valid(&self, l: Location) -> bool {
        self.blocks.get(l.block.index()).is_some_and(|b| l.statement_index < b.steps.len())
    }
    pub fn edges(&self, l: Location) -> impl Iterator<Item = (BranchValue, Location)> + '_ {
        let b = self.block(l);
        let next = l.successor_within_block();
        (next.statement_index < b.steps.len()).then_some((Normal, next)).into_iter().chain(
            b.exits
                .iter()
                .filter(move |_| next.statement_index == b.steps.len())
                .map(|&(v, b)| (v, b.start_location())),
        )
    }
}

impl Cfg {
    pub(crate) fn captured(&self, local: Local) -> bool {
        self.0.captured.contains(&local)
    }
    pub(crate) fn nameable(&self, at: Location, home: &MarkWitness, printed: Option<&str>) -> bool {
        match &self.0.block(at).guard {
            Some(GuardSource::Pattern) => printed.is_none(),
            Some(GuardSource::Argument { name, hidden }) => {
                printed.is_none_or(|word| word == name)
                    && !hidden.contains(&at)
                    && (hidden.is_empty() || solver::observations(home).iter().all(|o| !hidden.contains(&o.start.at())))
            }
            None => false,
        }
    }
    /// Locations in the original borrowck body, including intra-block edges.
    pub fn successors(&self, at: Location) -> impl Iterator<Item = (BranchValue, Location)> + '_ {
        self.0.edges(at)
    }
    /// Innermost natural loop in this view.
    pub fn loop_at(&self, at: Location) -> Option<LoopId> {
        self.0.inner(at.block)
    }
}
