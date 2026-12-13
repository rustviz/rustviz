//! A second interpreter of the borrowck body. No frozen effects,
//! solver loop map, constant transfer or monitor access extraction.
use super::*;
use mir::{
    visit::{MutatingUseContext as M, NonMutatingUseContext as N},
    Operand, Rvalue,
};

#[derive(Default)]
pub(super) struct Action {
    pub fields: BTreeSet<(Local, Vec<usize>)>,
    pub reads: BTreeSet<Local>,
    pub write: Option<Local>,
    pub dead: Option<Local>,
    pub address: Option<Local>,
    kills: BTreeSet<Local>,
    set: Option<Value>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Bits(u128),
    Source(Local),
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
        if c.is_use() && !matches!(c, MutatingUse(M::Store | M::Call | M::AsmOutput | M::Drop)) {
            let mut path = Vec::new();
            for proj in p.projection {
                if let mir::ProjectionElem::Field(i, _) = proj {
                    path.push(i.index())
                }
            }
            if path.len() == p.projection.len() {
                self.fields.insert((p.local, path));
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
    pub cleanup: bool,
    pub exits: Vec<(BranchValue, BasicBlock)>,
    test: Option<Value>,
    cases: Vec<u128>,
}
pub(super) struct Graph {
    pub blocks: Vec<Block>,
    pub loops: BTreeMap<LoopId, BTreeSet<BasicBlock>>,
    pub actions: BTreeMap<Location, Action>,
    excluded: BTreeSet<Local>,
    relevant: BTreeSet<Local>,
    bools: BTreeSet<Local>,
    pub view: View,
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
    let mut actions = BTreeMap::new();
    let mut excluded = BTreeSet::new();
    let mut blocks = vec![];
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
                        Rvalue::Aggregate(kind, _) => {
                            if let mir::AggregateKind::Adt(id, v, ..) = **kind {
                                let def = tcx.adt_def(id);
                                def.is_enum().then(|| Value::Bits(def.discriminant_for_variant(tcx, v).val))
                            } else {
                                None
                            }
                        }
                        Rvalue::Discriminant(p) => p.as_local().map(Value::Source),
                        _ => None,
                    };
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
        actions.insert(at, a);
        let mut block = Block {
            returns: matches!(term.kind, Term::Return),
            cleanup: b.is_cleanup,
            len: at.statement_index + 1,
            exits: vec![],
            cases: vec![],
            test: None,
        };
        if let Term::SwitchInt { discr, targets } = &term.kind {
            block.test = operand(discr);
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
    // DFS ancestry identifies headers. Find members using reverse reachability.
    let mut loops = BTreeMap::new();
    let mut prev = vec![vec![]; blocks.len()];
    let mut seen = BTreeSet::new();
    let mut stack = vec![(mir::START_BLOCK, vec![])];
    while let Some((bb, mut ancestors)) = stack.pop() {
        if !seen.insert(bb) {
            continue;
        }
        ancestors.push(bb);
        for &(_, to) in &blocks[bb.index()].exits {
            prev[to.index()].push(bb);
            if ancestors.contains(&to) {
                loops.entry(LoopId(to)).or_insert_with(BTreeSet::new).insert(bb);
            } else {
                stack.push((to, ancestors.clone()));
            }
        }
    }
    for (h, m) in &mut loops {
        let mut todo: Vec<_> = m.iter().copied().collect();
        *m = BTreeSet::from([h.0]);
        while let Some(b) = todo.pop() {
            if m.insert(b) {
                todo.extend(&prev[b.index()]);
            }
        }
    }
    let bools = body.local_decls.iter_enumerated().filter_map(|(l, d)| d.ty.is_bool().then_some(l)).collect();
    // An unrelated shifting register (e.g. six Option stores in
    // rv3_facts_review_1854) cannot prevent repetition of a control path.
    let mut relevant = BTreeSet::new();
    let mut pending: Vec<_> = blocks.iter().filter_map(|b| b.test).collect();
    while let Some(v) = pending.pop() {
        if let Value::Source(k) = v {
            if relevant.insert(k) {
                pending.extend(actions.values().filter(|a| a.write == Some(k)).filter_map(|a| a.set))
            }
        }
    }
    Graph { blocks, loops, actions, excluded, relevant, bools, view }
}

// A path-local store of symbolic expressions. Each fresh input gets
// a symbol. A branch adds a constraint to that symbol, even after the
// originating local dies. Renumber only for equality at cycle headers.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Env {
    slots: BTreeMap<Local, usize>,
    symbols: Vec<Constraint>,
}
#[derive(Clone, Default, PartialEq, Eq)]
struct Constraint {
    exact: Option<u128>,
    forbidden: BTreeSet<u128>,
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
        self.symbols
            .push(Constraint { exact: if let Value::Bits(n) = v { Some(n) } else { None }, ..Constraint::default() });
        fresh
    }
    pub fn block(&self, g: &Graph, bb: BasicBlock, branch: BranchValue) -> Option<Self> {
        if g.view == View::Borrowck {
            return Some(Self::default());
        }
        let mut env = self.clone();
        let b = &g.blocks[bb.index()];
        for i in 0..b.len {
            let a = &g.actions[&loc(bb.index(), i)];
            let rhs = a.set.map(|v| env.symbol(g, v));
            if let Some(test) = b.test.filter(|_| i + 1 == b.len) {
                let id = env.symbol(g, test);
                let c = &mut env.symbols[id];
                match branch {
                    Case(n) if c.exact.is_some_and(|k| k != n) => return None,
                    Case(n) => c.exact = Some(n),
                    Otherwise => c.forbidden.extend(&b.cases),
                    _ => {}
                }
                if c.exact.is_some_and(|n| c.forbidden.contains(&n))
                    || matches!(test,Value::Source(k) if g.bools.contains(&k))
                        && (0..2).all(|n| c.forbidden.contains(&n))
                {
                    return None;
                }
            }
            for l in a.kills.iter().copied().chain(a.dead) {
                env.slots.remove(&l);
            }
            if let (Some(k), Some(id)) = (a.write, rhs) {
                if !g.excluded.contains(&k) {
                    env.slots.insert(k, id);
                }
            }
        }
        let mut canonical = Self::default();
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
