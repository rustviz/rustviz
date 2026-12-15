//! Runtime examples for ambiguous loan displays. This is separate from
//! the borrow checker: never prune a loan or change a permission based on
//! the example. Record *events* on the unique known normal prefix, not a
//! prediction that a reference stays in a slot. Stop on the first unknown
//! branch or back edge. Unknown writes lose information.
//!
//! The examples are uncredited text. Positive text claims still have to
//! pass the independent checker, including its identity allow-list.
mod calls;
mod structural;

use rustc_hir::{def_id::DefId, LangItem};
use rustc_middle::{
    mir::*,
    ty::{self, Ty, TyCtxt},
};
use rustc_span::sym;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub(crate) struct Selection {
    pub order: BTreeMap<Location, usize>,
    pub writes: Vec<Write>,
    pub skipped: BTreeMap<Location, (Local, bool)>,
    pub closures: Vec<(DefId, Invocation)>,
    pub reborrows: BTreeMap<Local, Vec<(Location, Local)>>,
    pub handoff: Vec<(Location, Local, Local)>,
    pub last_call: BTreeMap<Local, (Location, String)>,
    pub through_call: BTreeMap<Local, (Location, String)>,
    pub removed: BTreeMap<Local, (Location, Local)>,
    pub replaced: BTreeSet<(Location, Local)>,
    pub switches: BTreeSet<Location>,
    pub unused_reads: BTreeSet<(Location, Local)>,
    pub pair: BTreeSet<Local>,
    pub length_tests: Vec<(Local, Location, Local, u128)>,
    pub guards: BTreeSet<Location>,
    pub pushes: BTreeMap<Location, Local>,
    pub drops: BTreeMap<(Location, Local), Payload>,
}

#[derive(Clone, Debug)]
pub(crate) struct Payload {
    pub variant: String,
    pub cleanup: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Invocation {
    pub holder: Local,
    pub error: bool,
    pub argument: Option<Local>,
}

#[derive(Clone, Debug)]
pub(crate) enum Change {
    Assign,
    Via(Local),
    Call(String),
    Swap,
    Destructor,
}

#[derive(Clone, Debug)]
pub(crate) struct Write {
    pub at: Location,
    pub until: usize,
    pub holder: Local,
    pub target: Local,
    pub mutable: bool,
    pub some: bool,
    pub suffix: String,
    pub via: Option<Local>,
    pub previous: Option<Local>,
    pub change: Change,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Slot(Local, Vec<usize>);

#[derive(Clone, Debug, Default)]
enum Value {
    #[default]
    Unknown,
    Number(u128),
    Text(usize),
    Empty(Local, bool),
    Pointer(Slot),
    Fields(Option<u128>, Vec<Value>, Option<Local>),
    First(Slot),
    Next(Slot),
}

impl Value {
    fn size(&self) -> usize {
        match self {
            Self::Fields(_, fields, _) => 1 + fields.iter().map(Self::size).sum::<usize>(),
            _ => 1,
        }
    }
    fn slot(&self) -> Option<Slot> {
        if let Self::Pointer(s) = self {
            Some(s.clone())
        } else {
            None
        }
    }
    fn number(&self) -> Option<u128> {
        match self {
            Self::Number(n) => Some(*n),
            Self::Empty(_, b) => Some(u128::from(*b)),
            _ => None,
        }
    }
    fn field(&self, i: usize) -> Option<&Value> {
        if let Self::Fields(_, v, _) = self {
            v.get(i)
        } else {
            None
        }
    }
    fn referent(&self) -> Option<Local> {
        let Slot(l, p) = self.slot()?;
        p.is_empty().then_some(l)
    }
}

struct Walk<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    memory: BTreeMap<Local, Value>,
    exposed: BTreeSet<Local>,
    named: BTreeSet<Local>,
    result: Selection,
}

fn option(tcx: TyCtxt<'_>, t: Ty<'_>) -> bool {
    t.ty_adt_def().is_some_and(|d| tcx.is_diagnostic_item(sym::Option, d.did()))
}

fn string(tcx: TyCtxt<'_>, t: Ty<'_>) -> bool {
    t.ty_adt_def().is_some_and(|d| tcx.is_lang_item(d.did(), LangItem::String))
}

impl<'a, 'tcx> Walk<'a, 'tcx> {
    // Chase only a unique, whole-place copy/move through compiler
    // temporaries. A source name describes the original operand.
    fn source(&self, mut l: Local) -> Local {
        for _ in 0..8 {
            if self.named.contains(&l) {
                break;
            }
            let mut defs =
                self.body.basic_blocks.iter().flat_map(|bb| &bb.statements).filter_map(|st| match &st.kind {
                    StatementKind::Assign(a) if a.0.local == l => Some(&a.1),
                    _ => None,
                });
            let Some(Rvalue::Use(Operand::Move(p) | Operand::Copy(p))) = defs.next() else { break };
            if !p.projection.is_empty() || defs.next().is_some() {
                break;
            }
            l = p.local;
        }
        l
    }

    fn resolve(&self, p: Place<'tcx>) -> Option<Slot> {
        let mut s = Slot(p.local, Vec::new());
        for e in p.projection {
            match e {
                ProjectionElem::Field(i, _) => s.1.push(i.index()),
                ProjectionElem::Downcast(_, v) if matches!(self.get(&s), Value::Fields(Some(i), ..) if *i==v.index() as u128) =>
                    {}
                ProjectionElem::Deref => s = self.get(&s).slot()?,
                _ => return None,
            }
        }
        Some(s)
    }

    fn get(&self, slot: &Slot) -> &Value {
        let mut v = self.memory.get(&slot.0).unwrap_or(&Value::Unknown);
        for &i in &slot.1 {
            v = v.field(i).unwrap_or(&Value::Unknown);
        }
        v
    }

    fn read(&self, op: &Operand<'tcx>) -> Value {
        if let Some(p) = op.place() {
            return self.resolve(p).map(|s| self.get(&s).clone()).unwrap_or_default();
        }
        if let Some(c) = op.constant() {
            if let Const::Val(v, t) = c.const_ {
                if matches!(t.kind(),ty::Ref(_,inner,_) if inner.is_str()) {
                    if let Some(bytes) = v.try_get_slice_bytes_for_diagnostics(self.tcx) {
                        return Value::Text(bytes.len());
                    }
                } else if t.is_bool() || t.is_integral() {
                    if let Some(n) = v.try_to_scalar_int() {
                        return Value::Number(n.to_bits(n.size()));
                    }
                }
            }
        }
        Value::Unknown
    }

    fn evaluate(&self, rv: &Rvalue<'tcx>) -> Option<Value> {
        let v = match rv {
            Rvalue::Use(op) => self.read(op),
            Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, p) => Value::Pointer(self.resolve(*p)?),
            Rvalue::Discriminant(p) => {
                let Value::Fields(Some(v), ..) = self.get(&self.resolve(*p)?) else { return None };
                Value::Number(*v)
            }
            Rvalue::Aggregate(k, ops) if ops.len() <= 12 => {
                let variant = match **k {
                    AggregateKind::Adt(id, i, ..) if self.tcx.adt_def(id).is_enum() => {
                        let adt = self.tcx.adt_def(id);
                        if adt
                            .variants()
                            .iter_enumerated()
                            .any(|(j, _)| adt.discriminant_for_variant(self.tcx, j).val != j.index() as u128)
                        {
                            return None;
                        }
                        Some(i.index() as u128)
                    }
                    AggregateKind::Adt(id, ..) if self.tcx.adt_def(id).is_struct() => None,
                    AggregateKind::Tuple | AggregateKind::Array(_) => None,
                    _ => return None,
                };
                let from = if ops.len() == 1 {
                    ops.iter().next()?.place().and_then(|p| p.as_local()).map(|l| self.source(l))
                } else {
                    None
                };
                Value::Fields(variant, ops.iter().map(|op| self.read(op)).collect(), from)
            }
            Rvalue::BinaryOp(op, args) => {
                let (l, r) = &**args;
                let (a, b) = (self.read(l).number()?, self.read(r).number()?);
                let unsigned = matches!(l.ty(self.body, self.tcx).kind(), ty::Uint(_));
                let yes = match op {
                    BinOp::Eq => a == b,
                    BinOp::Ne => a != b,
                    BinOp::Lt if unsigned => a < b,
                    BinOp::Lt if b == 0 => {
                        let ty::Int(int) = l.ty(self.body, self.tcx).kind() else { return None };
                        (a >> (int.bit_width()? - 1)) != 0
                    }
                    BinOp::Le if unsigned => a <= b,
                    BinOp::Gt if unsigned => a > b,
                    BinOp::Ge if unsigned => a >= b,
                    _ => return None,
                };
                Value::Number(u128::from(yes))
            }
            _ => return None,
        };
        Some(v)
    }

    fn invalidate(&mut self, l: Local) {
        if self.named.contains(&l) {
            for w in self.result.writes.iter_mut().rev().filter(|w| w.holder == l) {
                if w.until != usize::MAX {
                    break;
                }
                w.until = self.result.order.len() - 1;
            }
        }
    }

    // A reference passed to an unknown function or hidden in a
    // destructor may change an exposed place, even inside an ADT.
    // Unexposed stack locals (e.g. a previously computed length)
    // cannot be written by the callee. Raw address exposure stops
    // interpretation altogether.
    fn forget_exposed(&mut self) {
        for &l in &self.exposed {
            self.memory.remove(&l);
        }
        for w in self.result.writes.iter_mut().rev() {
            if w.until == usize::MAX && self.exposed.contains(&w.holder) {
                w.until = self.result.order.len() - 1;
            }
        }
    }

    fn forget(&mut self) {
        self.memory.clear();
        for w in self.result.writes.iter_mut().rev() {
            if w.until == usize::MAX {
                w.until = self.result.order.len() - 1;
            }
        }
    }

    fn put(&mut self, at: Location, slot: Slot, v: Value, change: Change) {
        self.invalidate(slot.0);
        if v.size() > 64 {
            self.memory.remove(&slot.0);
            return;
        }
        if self.named.contains(&slot.0) {
            self.note(at, &slot, &v, change);
        }
        if slot.1.is_empty() {
            self.memory.insert(slot.0, v);
            return;
        }
        let Some(mut part) = self.memory.get_mut(&slot.0) else { return };
        for &i in &slot.1 {
            // A store to a field severs the original constructor's
            // argument relation, even when the variant remains known.
            let Value::Fields(_, fields, source) = part else {
                self.memory.remove(&slot.0);
                return;
            };
            *source = None;
            let Some(f) = fields.get_mut(i) else {
                self.memory.remove(&slot.0);
                return;
            };
            part = f;
        }
        *part = v;
        if self.memory[&slot.0].size() > 64 {
            self.memory.remove(&slot.0);
        }
    }

    fn note(&mut self, at: Location, s: &Slot, value: &Value, change: Change) -> Option<()> {
        let tcx = self.tcx;
        let mut t = self.body.local_decls[s.0].ty;
        let mut suffix = String::new();
        for (depth, &i) in s.1.iter().enumerate() {
            match t.kind() {
                ty::Array(inner, _) | ty::Slice(inner) => {
                    suffix.push_str(&format!("[{i}]"));
                    t = *inner;
                }
                ty::Adt(d, args) if tcx.is_diagnostic_item(sym::Vec, d.did()) => {
                    suffix.push_str(&format!("[{i}]"));
                    t = args.type_at(0);
                }
                ty::Adt(d, args) if d.is_struct() => {
                    let f = d.non_enum_variant().fields.iter().nth(i)?;
                    suffix.push('.');
                    suffix.push_str(f.name.as_str());
                    t = f.ty(tcx, args);
                }
                ty::Adt(d, args) if d.is_enum() && matches!(change, Change::Swap) => {
                    let prefix = Slot(s.0, s.1[..depth].to_vec());
                    let Value::Fields(Some(tag), ..) = self.get(&prefix) else { return None };
                    let variant = d.variants().iter().nth(usize::try_from(*tag).ok()?)?;
                    t = variant.fields.iter().nth(i)?.ty(tcx, args);
                    suffix.push_str(" payload");
                }
                _ => return None,
            }
        }
        let some = option(tcx, t) && matches!(value, Value::Fields(Some(1), ..));
        let target = if some { value.field(0)? } else { value }.referent()?;
        if !self.named.contains(&target) || target == s.0 {
            return None;
        }
        let mutable = if some {
            let ty::Adt(_, a) = t.kind() else { return None };
            a.type_at(0).is_mutable_ptr()
        } else {
            t.is_mutable_ptr()
        };
        let via = self
            .named
            .iter()
            .find(|&&l| {
                self.body.local_decls[l].ty.is_mutable_ptr()
                    && self.memory.get(&l).and_then(Value::slot).as_ref() == Some(s)
            })
            .copied();
        self.result.writes.push(Write {
            at,
            until: usize::MAX,
            holder: s.0,
            target,
            mutable,
            some,
            suffix,
            via,
            previous: self.get(s).referent(),
            change,
        });
        Some(())
    }

    // The exact variant must still be in this local at the MIR drop.
    // Ignore user destructors, nested optional glue, aliases and partial
    // moves. Only name an unconditional, single field cleanup.
    fn payload(&self, l: Local) -> Option<Payload> {
        let tcx = self.tcx;
        let ty::Adt(adt, args) = *self.body.local_decls[l].ty.kind() else { return None };
        if !adt.is_enum() || adt.has_dtor(tcx) || !self.named.contains(&l) {
            return None;
        }
        let Value::Fields(Some(idx), fields, _) = self.memory.get(&l)? else { return None };
        let variant = adt.variants().iter().nth(usize::try_from(*idx).ok()?)?;
        if fields.len() != variant.fields.len() {
            return None;
        }
        let mut cleanup = None;
        let env = self.body.typing_env(tcx);
        for f in &variant.fields {
            let t = f.ty(tcx, args);
            if !t.needs_drop(tcx, env) {
                continue;
            }
            if cleanup.is_some() || !(string(tcx, t) || t.is_box()) {
                return None;
            }
            cleanup = Some(if t.is_box() { "boxed value".to_owned() } else { "String".to_owned() });
        }
        Some(Payload { variant: variant.name.to_string(), cleanup })
    }

    fn run(&mut self) {
        let mut bb = START_BLOCK;
        let body = self.body;
        let mut seen = BTreeSet::new();
        while seen.insert(bb) {
            let block = &body[bb];
            for (i, st) in block.statements.iter().enumerate() {
                let at = Location { block: bb, statement_index: i };
                self.result.order.insert(at, self.result.order.len());
                match &st.kind {
                    StatementKind::Assign(a) => {
                        let (dst, rv) = &**a;
                        // A raw address or union write can invalidate other
                        // fields without a normal typed store.
                        if matches!(rv, Rvalue::RawPtr(..)) {
                            return;
                        }
                        if let Rvalue::Ref(_, BorrowKind::Mut { .. }, p) = rv {
                            // Projections into an array may be opaque. Its
                            // enclosing allocation is still exposed.
                            if !p.is_indirect() {
                                self.exposed.insert(p.local);
                            }
                            if let Some(s) = self.resolve(*p) {
                                self.exposed.insert(s.0);
                            }
                        }
                        let mut v = self.evaluate(rv).unwrap_or_default();
                        if let Rvalue::Cast(
                            CastKind::PointerCoercion(ty::adjustment::PointerCoercion::Unsize, _),
                            op,
                            ty,
                        ) = rv
                        {
                            if ty.builtin_deref(true).is_some_and(|ty| ty.is_slice()) {
                                v = self.read(op);
                            }
                        }
                        // A moved-out payload cannot be used to describe a later drop.
                        if let Rvalue::Use(Operand::Move(p)) = rv {
                            if !p.projection.is_empty() && !p.is_indirect() {
                                self.invalidate(p.local);
                                self.memory.remove(&p.local);
                            }
                        }
                        if let Rvalue::Aggregate(_, ops) = rv {
                            for op in ops {
                                if let Operand::Move(p) = op {
                                    if !p.projection.is_empty() && !p.is_indirect() {
                                        self.invalidate(p.local);
                                        self.memory.remove(&p.local);
                                    }
                                }
                            }
                        }
                        let Some(s) = self.resolve(*dst) else {
                            if body.local_decls[dst.local].ty.is_box() {
                                self.memory.remove(&dst.local);
                            } else {
                                self.forget();
                            }
                            continue;
                        };
                        let change = if dst.is_indirect() { Change::Via(dst.local) } else { Change::Assign };
                        self.put(at, s, v, change);
                    }
                    StatementKind::StorageDead(l) | StatementKind::StorageLive(l) => {
                        self.invalidate(*l);
                        self.memory.remove(l);
                    }
                    StatementKind::SetDiscriminant { .. } => self.forget(),
                    _ => {}
                }
            }
            let at = Location { block: bb, statement_index: block.statements.len() };
            self.result.order.insert(at, self.result.order.len());
            bb = match &block.terminator().kind {
                TerminatorKind::Goto { target } | TerminatorKind::Assert { target, .. } => *target,
                TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => {
                    *real_target
                }
                TerminatorKind::SwitchInt { discr, targets } => {
                    let v = self.read(discr);
                    let Some(n) = v.number() else { return };
                    self.result.switches.insert(at);
                    let next = targets.target_for_value(n);
                    if let Value::Empty(l, empty) = v {
                        if !matches!(self.memory.get(&l), Some(Value::Text(n)) if (*n==0)==empty)
                            || structural::cyclic(body, bb)
                        {
                            bb = next;
                            continue;
                        }
                        self.result.skipped.insert(at, (l, empty));
                        // The skipped arm starts with a read through a
                        // reference. Require a unique predecessor and
                        // ensure it never executes on the selected path.
                        for target in targets.all_targets() {
                            if *target == next || body.basic_blocks.predecessors()[*target].len() != 1 {
                                continue;
                            }
                            for stmt in &body[*target].statements {
                                if let StatementKind::Assign(a) = &stmt.kind {
                                    if let Rvalue::Ref(_, BorrowKind::Shared, p) = &a.1 {
                                        if p.is_indirect() {
                                            self.result.unused_reads.insert((at, p.local));
                                        }
                                    }
                                    break;
                                }
                            }
                        }
                    }
                    next
                }
                TerminatorKind::Call { destination, target: Some(next), .. } => {
                    let v = self.call(at).unwrap_or_else(|| {
                        self.forget_exposed();
                        Value::Unknown
                    });
                    if let Some(s) = self.resolve(*destination) {
                        self.put(at, s, v, Change::Assign)
                    } else {
                        self.forget();
                    }
                    *next
                }
                TerminatorKind::Drop { place, target, .. } => {
                    let t = place.ty(body, self.tcx).ty;
                    if let Some(l) = place.as_local() {
                        if let Some(value) = self.payload(l) {
                            self.result.drops.insert((at, l), value);
                        }
                    }
                    if let Some(d) = t.ty_adt_def().and_then(|d| d.destructor(self.tcx)).filter(|d| d.did.is_local()) {
                        let Some(slot) = self.resolve(*place) else { return };
                        // A field destructor would run after this method
                        // and could write through another reference.
                        let plain = matches!(t.kind(), ty::Adt(adt, args)
                            if adt.is_struct() && adt.non_enum_variant().fields.iter().all(|f|
                                !f.ty(self.tcx, args).needs_drop(self.tcx, body.typing_env(self.tcx))));
                        if !plain || self.simple_store(d.did, at, &[Value::Pointer(slot)], true).is_none() {
                            self.forget_exposed();
                        }
                    } else if t.needs_drop(self.tcx, body.typing_env(self.tcx)) && !string(self.tcx, t) {
                        self.forget_exposed();
                    }
                    self.invalidate(place.local);
                    self.memory.remove(&place.local);
                    *target
                }
                _ => return,
            };
        }
    }
}

impl Selection {
    pub fn collect<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> Self {
        if body.basic_blocks.len() > 1024 || body.local_decls.len() > 4096 {
            return Self::default();
        }
        let named = body
            .var_debug_info
            .iter()
            .filter_map(|v| match v.value {
                VarDebugInfoContents::Place(p) => p.as_local(),
                _ => None,
            })
            .collect();
        let mut w =
            Walk { tcx, body, named, exposed: BTreeSet::new(), memory: BTreeMap::new(), result: Self::default() };
        w.run();
        // A static tooltip covers every iteration. Do not generalize
        // an example from the first visit to a repeated site.
        let mut repeats = BTreeMap::new();
        let mut once = |at: Location| *repeats.entry(at.block).or_insert_with(|| !structural::cyclic(body, at.block));
        w.result.writes.retain(|w| once(w.at));
        w.result.drops.retain(|&(at, _), _| once(at));
        w.result.pushes.retain(|&at, _| once(at));
        w.describe();
        w.result
    }
}
