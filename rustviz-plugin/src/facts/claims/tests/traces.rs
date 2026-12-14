//! A second interpreter of the borrowck body. No frozen effects,
//! solver loop map, constant transfer or monitor access extraction.
use super::*;
use mir::{
    visit::{MutatingUseContext as M, NonMutatingUseContext as N},
    Operand, Rvalue,
};

#[derive(Default)]
pub(super) struct Action {
    pub replaced: BTreeSet<(Local, Vec<usize>)>,
    pub outputs: Vec<Local>,
    pub fields: BTreeSet<(Local, Vec<usize>)>,
    pub reads: BTreeSet<Local>,
    pub write: Option<Local>,
    pub dead: Option<Local>,
    pub address: Option<Local>,
    pub handoff: Option<Location>,
    kills: BTreeSet<Local>,
    set: Option<Value>,
    cmp: Option<(mir::BinOp, Value, Value, Option<u64>)>,
    projected: Option<BTreeSet<u128>>,
}
impl Action {
    pub fn writes(&self) -> impl Iterator<Item = Local> + '_ {
        self.write.into_iter().chain(self.outputs.iter().copied())
    }
    pub fn defines(&self, l: Local) -> bool {
        self.write == Some(l) || self.outputs.contains(&l)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Value {
    Bits(u128),
    Source(Local),
    Load(usize, Scalar),
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Scalar {
    Bool,
    Byte,
    Signed,
    Char,
}

impl<'tcx> Visitor<'tcx> for Action {
    fn visit_place(&mut self, p: &mir::Place<'tcx>, c: PlaceContext, _: Location) {
        use PlaceContext::*;
        if matches!(c, MutatingUse(_) | NonMutatingUse(N::Move)) {
            self.kills.insert(p.local);
        }
        if c.is_use()
            && (!p.projection.is_empty() || !matches!(c, MutatingUse(M::Store | M::Call | M::AsmOutput | M::Drop)))
        {
            self.reads.insert(p.local);
        }
        if c.is_use() && !matches!(c, MutatingUse(M::Drop)) {
            let mut path = Vec::new();
            for proj in p.projection {
                if let mir::ProjectionElem::Field(i, _) = proj {
                    path.push(i.index())
                }
            }
            if path.len() == p.projection.len() {
                if matches!(c, MutatingUse(M::Store | M::Call | M::AsmOutput)) {
                    self.replaced.insert((p.local, path));
                } else {
                    self.fields.insert((p.local, path));
                }
            }
        }
        for proj in p.projection {
            if let mir::ProjectionElem::Index(index) = proj {
                self.reads.insert(index);
            }
        }
    }
    fn visit_local(&mut self, l: Local, c: PlaceContext, _: Location) {
        if c.is_use() {
            self.reads.insert(l);
        }
    }
}
fn operand(op: &Operand<'_>) -> Option<Value> {
    match op {
        Operand::Constant(k) if k.const_.ty().is_bool() || k.const_.ty().is_char() || k.const_.ty().is_integral() => {
            let i = k.const_.try_to_scalar_int()?;
            Some(Value::Bits(i.to_bits(i.size())))
        }
        _ => op.place()?.as_local().map(Value::Source),
    }
}
pub(super) struct Block {
    pub len: usize,
    pub returns: bool,
    pub diverges: bool,
    assertion: Option<bool>,
    pub cleanup: bool,
    pub exits: Vec<(BranchValue, BasicBlock)>,
    test: Option<Value>,
    cases: Vec<u128>,
    compare: Option<(Value, mir::BinOp, u128, bool)>,
}
pub(super) struct Graph {
    pub blocks: Vec<Block>,
    pub loops: BTreeMap<LoopId, BTreeSet<BasicBlock>>,
    pub actions: BTreeMap<Location, Action>,
    excluded: BTreeSet<Local>,
    relevant: BTreeSet<Local>,
    finite: BTreeMap<Local, BTreeSet<u128>>,
    pub view: View,
    pub empty: bool,
    signed: BTreeSet<Local>,
    characters: BTreeSet<Local>,
}
// Least fixed point of quiet predecessors of Unreachable. Unlike the
// renderer this does not follow a bounded chain separately for each edge.
fn dead(body: &mir::Body<'_>) -> BTreeSet<BasicBlock> {
    let mut set = BTreeSet::new();
    loop {
        let n = set.len();
        for (bb, b) in body.basic_blocks.iter_enumerated() {
            if b.statements.iter().all(|s| {
                matches!(
                    s.kind,
                    St::StorageLive(_) | St::StorageDead(_) | St::FakeRead(..) | St::PlaceMention(..) | St::Nop
                )
            }) && match b.terminator().kind {
                Term::Unreachable => true,
                Term::Goto { target } | Term::FalseEdge { real_target: target, .. } => set.contains(&target),
                _ => false,
            } {
                set.insert(bb);
            }
        }
        if n == set.len() {
            return set;
        }
    }
}
pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, body: &mir::Body<'tcx>, view: View) -> Graph {
    let dead = dead(body);
    let env = body.typing_env(tcx);
    let variants = |ty: rustc_middle::ty::Ty<'tcx>| -> Option<BTreeSet<u128>> {
        let ty::Adt(adt, args) = *tcx.erase_and_anonymize_regions(ty).kind() else { return None };
        if !adt.is_enum() {
            return None;
        }
        let choices = adt
            .variants()
            .iter_enumerated()
            .filter(|(_, v)| !v.fields.iter().any(|field| field.ty(tcx, args).is_privately_uninhabited(tcx, env)));
        Some(choices.map(|(v, _)| adt.discriminant_for_variant(tcx, v).val).collect())
    };
    let mut actions = BTreeMap::new();
    let mut excluded = BTreeSet::new();
    let mut blocks = vec![];
    let mut loads = Vec::new();
    let mut load = |p: mir::Place<'tcx>| {
        if let Some(l) = p.as_local() {
            return Some(Value::Source(l));
        }
        let t = p.ty(&body.local_decls, tcx).ty;
        let kind = if t.is_char() {
            Scalar::Char
        } else if t.is_bool() {
            Scalar::Bool
        } else if t == tcx.types.i8 {
            Scalar::Signed
        } else if t == tcx.types.u8 {
            Scalar::Byte
        } else {
            return None;
        };
        let id = loads.iter().position(|q| *q == p).unwrap_or_else(|| {
            loads.push(p);
            loads.len() - 1
        });
        Some(Value::Load(id, kind))
    };
    for (bb, b) in body.basic_blocks.iter_enumerated() {
        for (i, s) in b.statements.iter().enumerate() {
            let at = loc(bb.index(), i);
            let mut a = Action::default();
            match &s.kind {
                St::StorageLive(l) | St::StorageDead(l) => a.dead = Some(*l),
                St::SetDiscriminant { place, .. } => {
                    a.dead = place.as_local();
                    a.kills.insert(place.local);
                }
                St::Assign(pair) => {
                    a.visit_statement(s, at);
                    a.write = pair.0.as_local();
                    a.set = match &pair.1 {
                        Rvalue::Ref(_, kind, p) => {
                            a.address = p.as_local();
                            // Independently find the first consumer of this
                            // compiler temporary in the same straight-line block.
                            if let Some(w) = a.write.filter(|l| l.index() > body.arg_count && !body.local_decls[*l].is_user_variable()) {
                                let origin = s.source_info.span;
                                for j in i + 1..=b.statements.len() {
                                    let pos = loc(bb.index(), j);
                                    let mut uses = Action::default();
                                    let packed = if let Some(stmt) = b.statements.get(j) {
                                        if matches!(stmt.kind, St::StorageDead(l) | St::StorageLive(l) if l == w) {
                                            break;
                                        }
                                        uses.visit_statement(stmt, pos);
                                        matches!(&stmt.kind, St::Assign(pair) if matches!(&pair.1, Rvalue::Aggregate(_, args)
                                            if args.iter().any(|op| matches!(op, Operand::Move(p) if p.as_local() == Some(w)))))
                                    } else {
                                        uses.visit_terminator(b.terminator(),pos);
                                        false
                                    };
                                    if uses.reads.contains(&w) || uses.kills.contains(&w) {
                                        let span = body.source_info(pos).span;
                                        if !origin.is_dummy() && (j == i+1 && origin == span ||
                                            packed && span.from_expansion() && span.source_callsite().contains(origin)) {
                                            a.handoff = Some(pos);
                                        }
                                        break;
                                    }
                                }
                            }
                            if matches!(kind, mir::BorrowKind::Mut { .. }) {
                                excluded.insert(p.local);
                            }
                            None
                        }
                        Rvalue::RawPtr(_, p) => {
                            excluded.insert(p.local);
                            None
                        }
                        Rvalue::Use(op) => operand(op),
                        Rvalue::BinaryOp(op, args) => {
                            use mir::BinOp::*;
                            if matches!(op, Eq | Ne | Lt | Le | Gt | Ge) {
                                if let (Operand::Constant(c), _) | (_, Operand::Constant(c)) = &**args {
                                    if c.const_.ty().is_integral() {
                                        if let Some((x,y)) = operand(&args.0).zip(operand(&args.1)) {
                                            let width = c.const_.ty().is_signed().then(|| c.const_.try_to_scalar_int().unwrap().size().bits());
                                            a.cmp = Some((*op,x,y,width));
                                        }
                                    }
                                }
                            }
                            None
                        }
                        Rvalue::Aggregate(kind, _) => {
                            if let mir::AggregateKind::Adt(id, v, ..) = **kind {
                                let def = tcx.adt_def(id);
                                def.is_enum().then(|| Value::Bits(def.discriminant_for_variant(tcx, v).val))
                            } else {
                                None
                            }
                        }
                        Rvalue::Discriminant(p) => {
                            if p.as_local().is_none() {
                                a.projected = variants(p.ty(&body.local_decls, tcx).ty);
                            }
                            p.as_local().map(Value::Source)
                        }
                        _ => None,
                    };
                }
                St::PlaceMention(p) => {
                    a.reads.insert(p.local);
                    a.visit_statement(s, at);
                }
                St::Intrinsic(_) => a.visit_statement(s, at),
                _ => {}
            }
            actions.insert(at, a);
        }
        let at = body.terminator_loc(bb);
        let term = b.terminator();
        let mut a = Action::default();
        a.visit_terminator(term, at);
        if let Term::Call { destination, .. } = term.kind {
            a.write = destination.as_local();
        }
        if let Term::InlineAsm { operands, .. } = &term.kind {
            for op in operands {
                use mir::InlineAsmOperand::*;
                if let Out { place: Some(p), .. } | InOut { out_place: Some(p), .. } = op {
                    a.outputs.extend(p.as_local());
                }
            }
        }
        actions.insert(at, a);
        let mut block = Block {
            returns: match term.kind {
                Term::Return => true,
                Term::TailCall { .. } => !tcx.erase_and_anonymize_regions(body.local_decls[mir::RETURN_PLACE].ty).is_privately_uninhabited(tcx, env),
                _ => false,
            },
            diverges: false,
            assertion: None,
            cleanup: b.is_cleanup,
            len: at.statement_index + 1,
            exits: vec![],
            cases: vec![],
            compare: None,
            test: None,
        };
        if let Term::Assert { cond, expected, .. } = &term.kind {
            block.test = operand(cond);
            block.assertion = Some(*expected);
        }
        if let Term::SwitchInt { discr, targets } = &term.kind {
            block.test = operand(discr).or_else(|| load(discr.place()?));
            if let (Some(Value::Source(flag)), Some(st)) = (block.test, b.statements.last()) {
                if let St::Assign(pair) = &st.kind {
                    if let Rvalue::BinaryOp(op, args) = &pair.1 {
                        if pair.0.as_local() == Some(flag)
                            && matches!(op, mir::BinOp::Le | mir::BinOp::Lt | mir::BinOp::Ge | mir::BinOp::Gt)
                        {
                            block.compare = match (&args.0, &args.1) {
                                (Operand::Copy(x), c) => load(*x).zip(operand(c)).map(|(x, c)| (x, c, false)),
                                (c, Operand::Copy(x)) => load(*x).zip(operand(c)).map(|(x, c)| (x, c, true)),
                                _ => None,
                            }
                            .and_then(|(l, v, rev)| {
                                if let Value::Bits(k) = v {
                                    Some((l, *op, k, rev))
                                } else {
                                    None
                                }
                            });
                        }
                    }
                }
            }
            block.cases = targets.iter().map(|(i, _)| i).collect();
        }
        for (i, to) in term.successors().enumerate() {
            let v = match &term.kind {
                Term::SwitchInt { .. } => block.cases.get(i).copied().map_or(Otherwise, Case),
                Term::FalseEdge { .. } => {
                    if i == 0 {
                        Real
                    } else {
                        Imaginary
                    }
                }
                Term::Yield { resume, .. } if to != *resume => CoroutineDrop,
                Term::Drop { target, unwind, .. }
                    if to != *target && !matches!(unwind,mir::UnwindAction::Cleanup(u) if *u==to) =>
                {
                    CoroutineDrop
                }
                _ if body[to].is_cleanup && !b.is_cleanup => Unwind,
                Term::InlineAsm { targets, .. } if targets.len() > 1 => Asm(i as u32),
                _ => Normal,
            };
            if view == View::Borrowck || !(v == Imaginary || body[to].is_cleanup || dead.contains(&to)) {
                block.exits.push((v, to));
            }
        }
        blocks.push(block);
    }
    // Independent loop oracle: an edge enters a header if the target
    // dominates its source. Intersect predecessor dominators to convergence.
    let mut reachable = BTreeSet::new();
    let mut todo = vec![mir::START_BLOCK];
    let mut prev = vec![vec![]; blocks.len()];
    while let Some(b) = todo.pop() {
        if reachable.insert(b) {
            for &(_, t) in &blocks[b.index()].exits {
                prev[t.index()].push(b);
                todo.push(t)
            }
        }
    }
    if view == View::Runtime {
        for &bb in &reachable {
            let block = &mut blocks[bb.index()];
            let term = &body[bb].terminator().kind;
            let can_unwind = matches!(
                term.unwind(),
                Some(mir::UnwindAction::Continue | mir::UnwindAction::Cleanup(_) | mir::UnwindAction::Terminate(_))
            );
            block.diverges = match term {
                Term::Call { target, .. } => target.is_none() || can_unwind,
                Term::InlineAsm { options, .. } => can_unwind || options.contains(rustc_ast::InlineAsmOptions::NORETURN),
                Term::Assert { .. } | Term::FalseUnwind { .. } | Term::Drop { .. } => can_unwind,
                Term::TailCall { .. } => body.return_ty().is_never(),
                Term::Return | Term::Unreachable | Term::Goto { .. } | Term::SwitchInt { .. }
                | Term::UnwindResume | Term::UnwindTerminate(_) | Term::FalseEdge { .. }
                | Term::Yield { .. } | Term::CoroutineDrop => false,
            };
        }
    }
    let mut dom = vec![reachable.clone(); blocks.len()];
    dom[0] = BTreeSet::from([mir::START_BLOCK]);
    loop {
        let mut changed = false;
        for &bb in reachable.iter().skip(1) {
            let i = bb.index();
            let mut ds = dom[prev[i][0].index()].clone();
            ds.retain(|b| prev[i].iter().skip(1).all(|p| dom[p.index()].contains(b)));
            ds.insert(bb);
            if dom[i] != ds {
                dom[i] = ds;
                changed = true
            }
        }
        if !changed {
            break;
        }
    }
    let mut loops = BTreeMap::new();
    for &h in &reachable {
        if !prev[h.index()].iter().any(|b| dom[b.index()].contains(&h)) {
            continue;
        }
        let mut members = BTreeSet::new();
        todo.push(h);
        while let Some(b) = todo.pop() {
            if dom[b.index()].contains(&h) && members.insert(b) {
                todo.extend(&prev[b.index()])
            }
        }
        loops.insert(LoopId(h), members);
    }
    use rustc_middle::ty;
    let mut finite = BTreeMap::new();
    let mut signed = BTreeSet::new();
    let mut characters = BTreeSet::new();
    let empty = view == View::Runtime
        && body
            .args_iter()
            .any(|l| tcx.erase_and_anonymize_regions(body.local_decls[l].ty).is_privately_uninhabited(tcx, env));
    for (l, d) in body.local_decls.iter_enumerated() {
        if d.ty.is_bool() {
            finite.insert(l, BTreeSet::from([0, 1]));
        } else if d.ty.is_char() {
            characters.insert(l);
        } else if matches!(d.ty.kind(), ty::Uint(ty::UintTy::U8) | ty::Int(ty::IntTy::I8)) {
            if d.ty.is_signed() {
                signed.insert(l);
            }
            finite.insert(l, (0..256).collect());
        } else if let Some(options) = variants(d.ty) {
            finite.insert(l, options);
        }
    }
    // An unrelated shifting register (e.g. six Option stores in
    // rv3_facts_review_1854) cannot prevent repetition of a control path.
    let mut relevant = BTreeSet::new();
    let mut pending: Vec<_> = blocks.iter().filter_map(|b| b.test).collect();
    pending.extend(blocks.iter().filter_map(|b| b.compare.map(|c| c.0)));
    for (_, x, y, _) in actions.values().filter_map(|a| a.cmp) {
        pending.extend([x,y]);
    }
    while let Some(v) = pending.pop() {
        if let Value::Source(k) = v {
            if relevant.insert(k) {
                pending.extend(actions.values().filter(|a| a.write == Some(k)).filter_map(|a| a.set))
            }
        }
    }
    Graph { blocks, loops, actions, excluded, relevant, finite, view, empty, characters, signed }
}

// A path-local store of symbolic expressions. Each fresh input gets
// a symbol. A branch adds a constraint to that symbol, even after the
// originating local dies. Renumber only for equality at cycle headers.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Env {
    slots: BTreeMap<Local, usize>,
    symbols: Vec<Constraint>,
    comparison: Option<(Value, Constraint)>,
}
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Constraint {
    possible: Option<BTreeSet<u128>>,
    exact: Option<u128>,
    forbidden: BTreeSet<u128>,
    // Half-open scalar interval. Unlike the solver, keep both endpoints
    // and search directly for a non-surrogate, non-excluded code point.
    chars: Option<(u128, u128)>,
}
impl Constraint {
    fn viable(&self) -> bool {
        if let Some((lo, hi)) = self.chars {
            let valid = |n: u128| char::from_u32(n as u32).is_some() && !self.forbidden.contains(&n);
            if let Some(x) = self.exact {
                return (lo..hi).contains(&x) && valid(x);
            }
            return (lo..hi).any(valid);
        }
        self.possible.as_ref().is_none_or(|s| !s.is_empty() && self.exact.is_none_or(|n| s.contains(&n)))
    }
}
impl Env {
    fn symbol(&mut self, g: &Graph, v: Value) -> usize {
        let fresh = self.symbols.len();
        if let Value::Source(l) = v {
            if !g.excluded.contains(&l) {
                if let Some(i) = self.slots.get(&l) {
                    return *i;
                }
                self.slots.insert(l, fresh);
            }
        }
        self.symbols.push(Constraint {
            chars: (matches!(v,Value::Source(l) if g.characters.contains(&l))
                || matches!(v, Value::Load(_, Scalar::Char)))
            .then_some((0, 0x110000)),
            possible: match v {
                Value::Source(l) => g.finite.get(&l).cloned(),
                Value::Load(_, Scalar::Bool) => Some(BTreeSet::from([0, 1])),
                Value::Load(_, Scalar::Byte | Scalar::Signed) => Some((0..256).collect()),
                _ => None,
            },
            exact: if let Value::Bits(n) = v { Some(n) } else { None },
            ..Constraint::default()
        });
        fresh
    }
    pub fn block(&self, g: &Graph, bb: BasicBlock, branch: BranchValue) -> Option<Self> {
        if g.view == View::Borrowck {
            return Some(Self::default());
        }
        let mut env = self.clone();
        let b = &g.blocks[bb.index()];
        // Preserve just the previous comparison across a block
        // containing only the next compare and its switch.
        let previous = env.comparison.take().filter(|_| b.len == 2);
        for i in 0..b.len {
            let a = &g.actions[&loc(bb.index(), i)];
            let cmp = a.cmp.and_then(|(op, x, y, width)| {
                use mir::BinOp::*;
                let mut exact = |v| {
                    let i = env.symbol(g, v);
                    env.symbols[i].exact
                };
                let (x,y) = (exact(x)?, exact(y)?);
                let order = if let Some(w) = width {
                    let signed = |v: u128| ((v << (128-w)) as i128) >> (128-w);
                    signed(x).cmp(&signed(y))
                } else { x.cmp(&y) };
                Some(Value::Bits(match op {
                    Lt => order.is_lt(), Le => order.is_le(), Gt => order.is_gt(),
                    Ge => order.is_ge(), Eq => order.is_eq(), Ne => order.is_ne(),
                    _ => unreachable!(),
                } as u128))
            });
            let rhs = a.set.or(cmp).map(|v| env.symbol(g, v)).or_else(|| {
                let possible = a.projected.clone()?;
                env.symbols.push(Constraint { possible: Some(possible), ..Constraint::default() });
                Some(env.symbols.len() - 1)
            });
            if let Some(test) = b.test.filter(|_| i + 1 == b.len) {
                let id = env.symbol(g, test);
                let c = &mut env.symbols[id];
                let branch = match b.assertion {
                    Some(pass) => Case(u128::from(pass ^ (branch == Unwind))),
                    None => branch,
                };
                match branch {
                    Case(n) if c.exact.is_some_and(|k| k != n) => return None,
                    Case(n) => c.exact = Some(n),
                    Otherwise => c.forbidden.extend(&b.cases),
                    _ => {}
                }
                if let Some(options) = &mut c.possible {
                    options.retain(|n| !c.forbidden.contains(n) && c.exact.is_none_or(|x| x == *n));
                    if options.is_empty() {
                        return None;
                    }
                }
                if !c.viable() || c.exact.is_some_and(|n| c.forbidden.contains(&n)) {
                    return None;
                }
                if let Some((l, op, n, rev)) = b.compare {
                    use mir::BinOp::*;
                    let truth = c.exact.or_else(|| c.possible.as_ref()?.first().copied())? != 0;
                    let x = env.symbol(g, l);
                    let x = &mut env.symbols[x];
                    if let Some((_, prior)) = previous.as_ref().filter(|(p, _)| *p == l) {
                        *x = prior.clone();
                    }
                    if matches!(l, Value::Source(k) if g.characters.contains(&k))
                        || matches!(l, Value::Load(_, Scalar::Char))
                    {
                        let (lo, hi) = x.chars.get_or_insert((0, 0x110000));
                        let upper = matches!(op, Lt | Le) ^ rev;
                        let closed = matches!(op, Le | Ge);
                        if upper == truth {
                            *hi = (*hi).min(n + u128::from(closed == truth))
                        } else {
                            *lo = (*lo).max(n + u128::from(closed != truth))
                        }
                    } else if let Some(opts) = &mut x.possible {
                        let num = |n: u128| {
                            if matches!(l,Value::Source(k) if g.signed.contains(&k))
                                || matches!(l, Value::Load(_, Scalar::Signed))
                            {
                                n as i8 as i16
                            } else {
                                n as i16
                            }
                        };
                        opts.retain(|&k| {
                            let (a, b) = if rev { (num(n), num(k)) } else { (num(k), num(n)) };
                            (match op {
                                Le => a <= b,
                                Lt => a < b,
                                Ge => a >= b,
                                Gt => a > b,
                                _ => unreachable!(),
                            }) == truth
                        });
                    }
                    if matches!(l, Value::Load(..)) || matches!(l, Value::Source(k) if g.excluded.contains(&k)) {
                        env.comparison = Some((l, x.clone()));
                    }
                    if !x.viable() {
                        return None;
                    }
                }
            }
            for l in a.kills.iter().copied().chain(a.dead) {
                env.slots.remove(&l);
            }
            if let (Some(k), Some(id)) = (a.write, rhs) {
                if !g.excluded.contains(&k) {
                    // Assignment establishes the destination type even for a
                    // fresh symbol copied from an excluded mutable source.
                    if env.symbols[id].possible.is_none() {
                        env.symbols[id].possible = g.finite.get(&k).cloned();
                    }
                    env.slots.insert(k, id);
                }
            }
        }
        let mut canonical = Self { comparison: env.comparison, ..Self::default() };
        let mut ids = BTreeMap::new();
        for (k, id) in env.slots {
            if !g.relevant.contains(&k) {
                continue;
            }
            let new = *ids.entry(id).or_insert_with(|| {
                canonical.symbols.push(env.symbols[id].clone());
                canonical.symbols.len() - 1
            });
            canonical.slots.insert(k, new);
        }
        Some(canonical)
    }
}
