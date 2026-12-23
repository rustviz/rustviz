//! Reference origins along a straight-line MIR prefix. Stop at every
//! switch, including tests of constants. Only operands and projections
//! propagate origins. No data selects a path or determines a payload.
//! These descriptions are uncredited unless independently checked.
mod calls;

use rustc_hir::{def_id::DefId, LangItem};
use rustc_middle::{
    mir::*,
    ty::{self, Ty, TyCtxt},
};
use rustc_span::sym;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub(crate) struct Selection {
    pub closures: Vec<(DefId, Invocation)>,
}

#[derive(Clone, Debug)]
pub(crate) struct Invocation {
    pub holder: Local,
    pub error: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Slot(Local, Vec<usize>);

#[derive(Clone, Debug, Default)]
enum Origin {
    #[default]
    Unknown,
    Pointer(Slot),
    Fields(Option<usize>, Vec<Origin>),
}

impl Origin {
    fn size(&self) -> usize {
        match self {
            Self::Fields(_, fields) => 1 + fields.iter().map(Self::size).sum::<usize>(),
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
    fn field(&self, i: usize) -> Option<&Origin> {
        if let Self::Fields(_, v) = self {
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
    memory: BTreeMap<Local, Origin>,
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
                ProjectionElem::Downcast(_, v) if matches!(self.get(&s), Origin::Fields(Some(i), ..) if *i==v.index()) =>
                    {}
                ProjectionElem::Deref => s = self.get(&s).slot()?,
                _ => return None,
            }
        }
        Some(s)
    }

    fn get(&self, slot: &Slot) -> &Origin {
        let mut v = self.memory.get(&slot.0).unwrap_or(&Origin::Unknown);
        for &i in &slot.1 {
            v = v.field(i).unwrap_or(&Origin::Unknown);
        }
        v
    }

    fn read(&self, op: &Operand<'tcx>) -> Origin {
        if let Some(p) = op.place() {
            return self.resolve(p).map(|s| self.get(&s).clone()).unwrap_or_default();
        }
        Origin::Unknown
    }

    fn origin(&self, rv: &Rvalue<'tcx>) -> Option<Origin> {
        let v = match rv {
            Rvalue::Use(op) => self.read(op),
            Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, p) => Origin::Pointer(self.resolve(*p)?),
            Rvalue::Aggregate(k, ops) if ops.len() <= 12 => {
                let variant = match **k {
                    AggregateKind::Adt(id, i, ..) if self.tcx.adt_def(id).is_enum() => {
                        Some(i.index())
                    }
                    AggregateKind::Adt(id, ..) if self.tcx.adt_def(id).is_struct() => None,
                    AggregateKind::Tuple | AggregateKind::Array(_) => None,
                    _ => return None,
                };
                Origin::Fields(variant, ops.iter().map(|op| self.read(op)).collect())
            }
            _ => return None,
        };
        Some(v)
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
    }

    fn forget(&mut self) {
        self.memory.clear();
    }

    fn put(&mut self, slot: Slot, v: Origin) {
        if v.size() > 64 {
            self.memory.remove(&slot.0);
            return;
        }
        if slot.1.is_empty() {
            self.memory.insert(slot.0, v);
            return;
        }
        let Some(mut part) = self.memory.get_mut(&slot.0) else { return };
        for &i in &slot.1 {
            let Origin::Fields(_, fields) = part else {
                self.memory.remove(&slot.0);
                return;
            };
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

    fn run(&mut self) {
        let mut bb = START_BLOCK;
        let body = self.body;
        let mut seen = BTreeSet::new();
        while seen.insert(bb) {
            let block = &body[bb];
            for (_, st) in block.statements.iter().enumerate() {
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
                        let mut v = self.origin(rv).unwrap_or_default();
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
                                self.memory.remove(&p.local);
                            }
                        }
                        if let Rvalue::Aggregate(_, ops) = rv {
                            for op in ops {
                                if let Operand::Move(p) = op {
                                    if !p.projection.is_empty() && !p.is_indirect() {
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
                        self.put(s, v);
                    }
                    StatementKind::StorageDead(l) | StatementKind::StorageLive(l) => {
                        self.memory.remove(l);
                    }
                    StatementKind::SetDiscriminant { .. } => self.forget(),
                    _ => {}
                }
            }
            let at = Location { block: bb, statement_index: block.statements.len() };
            bb = match &block.terminator().kind {
                TerminatorKind::Goto { target } | TerminatorKind::Assert { target, .. } => *target,
                TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => {
                    *real_target
                }
                TerminatorKind::SwitchInt { .. } => return,
                TerminatorKind::Call { destination, target: Some(next), .. } => {
                    let v = self.call(at).unwrap_or_else(|| {
                        self.forget_exposed();
                        Origin::Unknown
                    });
                    if let Some(s) = self.resolve(*destination) {
                        self.put(s, v)
                    } else {
                        self.forget();
                    }
                    *next
                }
                TerminatorKind::Drop { place, target, .. } => {
                    let t = place.ty(body, self.tcx).ty;
                    if let Some(d) = t.ty_adt_def().and_then(|d| d.destructor(self.tcx)).filter(|d| d.did.is_local()) {
                        let Some(slot) = self.resolve(*place) else { return };
                        // A field destructor would run after this method
                        // and could write through another reference.
                        let plain = matches!(t.kind(), ty::Adt(adt, args)
                            if adt.is_struct() && adt.non_enum_variant().fields.iter().all(|f|
                                !crate::facts::type_parts::field_ty(self.tcx, body, f, args).needs_drop(self.tcx, body.typing_env(self.tcx))));
                        if !plain || self.simple_store(d.did, &[Origin::Pointer(slot)]).is_none() {
                            self.forget_exposed();
                        }
                    } else if t.needs_drop(self.tcx, body.typing_env(self.tcx)) && !string(self.tcx, t) {
                        self.forget_exposed();
                    }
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
        w.result
    }
}
