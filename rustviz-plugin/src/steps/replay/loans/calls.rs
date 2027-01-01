//! Each ordinary reference argument has a dedicated temporary and
//! one last constraint to its own instance of a bound input region.
use super::{bad, position, Check, Origin, PoloniusInput, Walk};
use crate::steps::history::{Action::*, *};
use rustc_middle::{
    mir::{self, Operand},
    ty::{self, TyCtxt},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub(super) struct Formal {
    call: Id,
    argument: usize,
    at: [usize; 2],
    local: usize,
    region: usize,
}

// Find the final edge of a fresh argument temporary. Other edges
// need not be isolated. In particular, a named reference can supply
// many different operands. An input here is a leaf, introduced just
// once, never a universal or the region in another local's type.
pub(super) fn terminal_edges(raw: &PoloniusInput) -> BTreeMap<usize, (usize, usize)> {
    let mut other: BTreeSet<_> = raw
        .universal_region
        .iter()
        .map(|r| r.as_usize())
        .chain(
            raw.use_of_var_derefs_origin
                .iter()
                .map(|(_, r)| r.as_usize()),
        )
        .collect();
    let mut targets = BTreeSet::new();
    let mut edges = BTreeMap::new();
    for &(sup, sub, at) in &raw.subset_base {
        let (a, b) = (sup.as_usize(), sub.as_usize());
        other.insert(a);
        if !targets.insert(b) {
            other.insert(b);
        }
        edges
            .entry(a)
            .and_modify(|e| *e = None)
            .or_insert(Some((at.as_usize(), b)));
    }
    edges
        .into_iter()
        .filter_map(|(from, edge)| {
            let (point, to) = edge?;
            (!other.contains(&to)).then_some((from, (point, to)))
        })
        .collect()
}

// A reference inside the receiver such as &Vec<&Book> has to
// outlive the borrow of the receiver itself. Thus even a fresh,
// independent outer formal can have several incoming edges. An
// instantiated element parameter, as in push(&a), can go on to
// supply other places. Check that exact instance at this call.
fn nested_formal<'tcx>(
    tcx: TyCtxt<'tcx>,
    func: &Operand<'tcx>,
    arg: usize,
    source: usize,
    point: usize,
    raw: &PoloniusInput,
) -> Option<usize> {
    let Operand::Constant(f) = func else {
        return None;
    };
    let ty::FnDef(def, params) = *f.const_.ty().kind() else {
        return None;
    };
    let sig = tcx
        .fn_sig(def)
        .instantiate(tcx, params)
        .skip_norm_wip()
        .skip_binder();
    let ty::Ref(r, inner, _) = *sig.inputs().get(arg)?.kind() else {
        return None;
    };
    let mut edges = raw
        .subset_base
        .iter()
        .filter_map(|&(a, b, at)| (a.as_usize() == source && at.as_usize() == point).then_some(b));
    let target = edges.next()?;
    if edges.next().is_some() {
        return None;
    }
    match r.kind() {
        ty::ReVar(expected) if expected.as_usize() == target.as_usize() => {}
        ty::ReBound(..) if inner.walk().any(|a| a.as_region().is_some()) => {
            if raw.universal_region.contains(&target)
                || raw
                    .use_of_var_derefs_origin
                    .iter()
                    .any(|&(_, v)| v == target)
                || raw
                    .subset_base
                    .iter()
                    .any(|&(a, b, p)| a == target || b == target && p.as_usize() != point)
            {
                return None;
            }
        }
        _ => return None,
    }
    Some(target.as_usize())
}

impl<'tcx> Walk<'_, 'tcx> {
    // The compiler can save a copy (or a reborrow) of r, then
    // destroy r's storage while preparing a later argument. Identify
    // the actual operand by position and its last use at the terminator.
    pub(super) fn arguments(
        &mut self,
        tcx: TyCtxt<'tcx>,
        h: &mut History,
        raw: &PoloniusInput,
    ) -> Check<()> {
        let b = &self.facts.body;
        let table = self
            .facts
            .location_table
            .as_ref()
            .ok_or(bad(0, "locations"))?;
        let edges = terminal_edges(raw);
        let mut taken = BTreeSet::new();
        for (i, &loc) in self.path.iter().enumerate() {
            let block = &b[loc.block];
            if loc.statement_index != block.statements.len() {
                continue;
            }
            let mir::TerminatorKind::Call { func, args, .. } = &block.terminator().kind else {
                continue;
            };
            let Some(end) = self
                .events(i)
                .find(|&k| matches!(h.events[k].action, Complete { .. }))
            else {
                continue;
            };
            let Complete { call } = h.events[end].action else {
                unreachable!()
            };
            if matches!(
                h.events[call].action,
                Call {
                    format: Some(_),
                    ..
                }
            ) {
                continue;
            }
            if call <= end || !self.events(i).contains(&call) {
                return Err(bad(i, "return edge"));
            }
            let Call { args: inputs, .. } = &h.events[call].action else {
                return Err(bad(i, "missing delivery"));
            };
            if inputs.len() != args.len() {
                return Err(bad(i, "argument count"));
            }
            for (argument, (arg, input)) in args.iter().zip(inputs).enumerate() {
                if !arg.node.ty(&b.local_decls, tcx).is_ref() {
                    continue;
                }
                let (Operand::Move(p) | Operand::Copy(p)) = arg.node else {
                    return Err(bad(i, "argument temporary"));
                };
                let c = self
                    .carriers
                    .get(&p.local)
                    .ok_or(bad(i, "argument carrier"))?;
                if !p.projection.is_empty()
                    || self.outline.named(p.local).is_some()
                    || c.last != Some(i)
                {
                    return Err(bad(i, "argument lifetime"));
                }
                let call_point = table.mid_index(loc).as_usize();
                let (point, region) = edges
                    .get(&c.region)
                    .copied()
                    .or_else(|| {
                        nested_formal(tcx, func, argument, c.region, call_point, raw)
                            .map(|r| (call_point, r))
                    })
                    .ok_or(bad(i, "formal region"))?;
                if point != table.mid_index(loc).as_usize() || !taken.insert(region) {
                    return Err(bad(i, "call constraint"));
                }
                if matches!(
                    b.local_decls[p.local].ty.kind(),
                    ty::Ref(_, _, mir::Mutability::Mut)
                ) && c.origin.is_some()
                {
                    let root = c.root.ok_or(bad(i, "unnamed mutable argument"))?;
                    self.writes.entry(call).or_default().push(root);
                }
                self.evidence.formals.push(Formal {
                    call,
                    argument,
                    at: position(loc),
                    local: p.local.index(),
                    region,
                });
                // A private pointer slot has its own shared issue.
                // The visible input is the value stored in the slot.
                let base = self
                    .temporaries
                    .addresses
                    .locals
                    .get(&p.local)
                    .copied()
                    .flatten();
                let c = if let Some(slot) = base.filter(|l| self.outline.named(*l).is_none()) {
                    let w = self
                        .evidence
                        .pointer_slots
                        .get(&slot.index())
                        .ok_or(bad(i, "missing outer address"))?;
                    let pointer = self
                        .carriers
                        .get(&slot)
                        .ok_or(bad(i, "missing private pointer"))?;
                    let start = pointer.last.ok_or(bad(i, "unused private pointer"))?;
                    if c.trail.as_slice() != [w.index]
                        || position(self.path[start]) != w.reserve
                        || c.origin.is_some()
                        || pointer.operand != c.operand
                        || c.first <= start
                    {
                        return Err(bad(i, "different saved pointer"));
                    }
                    if let Input::From(operand) = *input {
                        self.packed.extend(pointer.trail.iter().map(|&index| {
                            super::format::Held {
                                start,
                                until: i,
                                index,
                                by: Some(Holder::Argument { operand, call }),
                            }
                        }));
                    }
                    pointer
                } else {
                    c
                };
                if *input == Input::Constant && c.origin == Some(Origin::Literal) {
                    continue;
                }
                let Input::From(operand) = *input else {
                    return Err(bad(i, "lost argument"));
                };
                if c.operand != Some(operand) || operand >= end || self.points[operand] > c.first {
                    return Err(bad(i, "argument order"));
                }
                match h.events[operand].action {
                    Borrow { .. } if c.origin == Some(Origin::Issue(operand)) => {}
                    Lend { .. }
                        if c.origin.is_none()
                            && c.root.is_none()
                            && self.evidence.temporaries.get(&operand).is_some_and(|w| {
                                c.trail.iter().copied().eq(std::iter::once(w.index).chain(
                                    self.evidence
                                        .forwarded
                                        .get(&operand)
                                        .into_iter()
                                        .flatten()
                                        .map(|p| p.index),
                                ))
                            }) =>
                    {
                        if self
                            .saved
                            .insert(p.local, Holder::Argument { operand, call })
                            .is_some()
                        {
                            return Err(bad(i, "two users of a temporary"));
                        }
                        self.evidence.arguments.insert(operand, p.local.index());
                        continue;
                    }
                    Read {
                        source,
                        mode: Mode::Copy | Mode::Share,
                        receipt,
                    } if h
                        .shared
                        .references
                        .get(&receipt)
                        .is_some_and(|r| Some(r.origin) == c.origin && r.slot == source.slot) => {}
                    _ => return Err(bad(i, "argument supplier")),
                }
                let Some(Origin::Issue(issue)) = c.origin else {
                    continue;
                };
                let mut through = None;
                if let Some(base) = base.filter(|l| self.outline.named(*l).is_some()) {
                    let loan = h.shared.loans.get(&issue).ok_or(bad(i, "pointer loan"))?;
                    let pointer = self.carriers.get(&base).ok_or(bad(i, "pointer source"))?;
                    let start = self.points[operand] - 1;
                    if self.outline.named(base) != Some(loan.owner)
                        || pointer.receipt != Some(loan.receipt)
                        || !pointer.live(start)
                    {
                        return Err(bad(start, "pointer receipt"));
                    }
                    if let Some(Origin::Issue(inner)) = pointer.origin {
                        through = Some(inner);
                        self.packed.extend(pointer.trail.iter().map(|&index| {
                            super::format::Held {
                                start,
                                until: i,
                                index,
                                by: Some(Holder::Argument { operand, call }),
                            }
                        }));
                        self.last_operand.record(call, operand, &pointer.trail);
                    }
                }
                if self
                    .saved
                    .insert(p.local, Holder::Argument { operand, call })
                    .is_some()
                    || h.shared
                        .arguments
                        .insert(
                            operand,
                            Waiting {
                                issue,
                                call,
                                through,
                            },
                        )
                        .is_some()
                {
                    return Err(bad(i, "reused argument"));
                }
                self.last_operand.record(call, operand, &c.trail);
                self.evidence.arguments.insert(operand, p.local.index());
            }
        }
        Ok(())
    }
}

#[test]
fn each_formal_needs_its_own_edge_at_the_call() {
    use super::{prove, Error, Machine};
    use crate::steps::{compiler_test::with_compiler, lowered};
    for (source, name, count) in [
        ("11/methods", "count", 1),
        ("11/holders", "literal", 2),
        ("11/holders", "repeated", 2),
        ("16/change", "distinct", 2),
        ("16/change", "together", 2),
        ("16/reservations", "through", 5),
    ] {
        with_compiler(source, move |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let inspect = |change: &dyn Fn(&mut PoloniusInput)| {
                let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let mut h = m.trace().unwrap();
                let mut input = m.facts.input_facts.as_deref().unwrap().clone();
                change(&mut input);
                prove(&m, &input, &mut h)
            };
            let evidence = inspect(&|_| {}).unwrap();
            assert_eq!(evidence.formals.len(), count);
            for f in evidence.formals {
                let missing = inspect(&|raw| {
                    raw.subset_base.retain(|(_, r, _)| r.as_usize() != f.region);
                });
                assert!(matches!(
                    missing,
                    Err(Error::Loan {
                        reason: "formal region",
                        ..
                    })
                ));
                // Keep the complete global graph. Change only the point.
                let moved = inspect(&|raw| {
                    let point = raw.cfg_edge[0].0;
                    let edge = raw
                        .subset_base
                        .iter_mut()
                        .find(|(_, r, _)| r.as_usize() == f.region)
                        .unwrap();
                    assert_ne!(point, edge.2);
                    edge.2 = point;
                });
                assert!(matches!(
                    moved,
                    Err(Error::Loan {
                        reason: "call constraint",
                        ..
                    })
                ));
                let unused = inspect(&|raw| {
                    raw.var_used_at.retain(|(l, _)| l.index() != f.local);
                });
                assert!(matches!(
                    unused,
                    Err(Error::Loan {
                        reason: "MIR accesses",
                        ..
                    })
                ));
            }
        });
    }
}
