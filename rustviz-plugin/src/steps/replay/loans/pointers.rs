//! Keep the compiler inputs for the page reader. The local that
//! supplied a pointer is still identifiable when its loan set is empty.
use super::{bad, position, Check, PoloniusInput, Walk};
use crate::steps::written::Slot;
use rustc_middle::mir::{self, Local, Operand, Rvalue, StatementKind as S, TerminatorKind as T};
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub(in crate::steps) struct Instructions {
    /// Ordinary path and number of instructions through each event.
    pub path: Vec<[usize; 2]>,
    pub points: Vec<usize>,
    /// Source boundaries of public effects and margins between
    /// compiled items on the ordinary path.
    pub parts: Vec<usize>,
    pub intervals: Vec<[usize; 2]>,
    pub braces: BTreeMap<Slot, usize>,
    /// Prefix at each switch and index of the first instruction
    /// in the selected arm, past any empty candidate.
    pub switches: Vec<[usize; 2]>,
    /// Named mutable pointers with a StorageDead on this path.
    pub storage: BTreeMap<Slot, (usize, rustc_span::Span)>,
    /// Individual installations in execution order. Dates count instructions
    /// including the defining or using instruction. Zero is entry.
    pub pointers: Vec<Pointer>,
    /// Empty declarations have a compiler local, too. Keep their
    /// mention dates even when an installation follows later.
    pub named: BTreeMap<Slot, usize>,
    pub uses: BTreeMap<usize, Vec<usize>>,
    /// For each copied element, the private pointer, date, target and expression.
    pub elements: BTreeMap<usize, (usize, Option<Slot>, rustc_span::Span)>,
}

#[derive(Debug)]
pub(in crate::steps) struct Pointer {
    pub local: usize,
    pub slot: Option<Slot>,
    pub from: Source,
    pub defined: usize,
    pub used: Option<usize>,
}

#[derive(Debug, Clone, Copy)]
pub(in crate::steps) enum Source {
    Parameter,
    Literal,
    Borrow(Option<usize>),
    Call,
    Local(usize),
    Element(usize),
    Reborrow(usize),
    // A reference to a compiler temporary can forward a saved
    // address. Preserve the identity of that inner pointer.
    Saved(usize),
    // Vec's Deref returns a slice used by an ordinary argument.
    Slice(usize),
    // The private call changes &String to &str. Ordinary copies
    // and reborrows preserve the referent type.
    Conversion(usize),
}

impl Walk<'_, '_> {
    pub(super) fn instructions(&self, raw: &PoloniusInput, parts: &[usize]) -> Check<Instructions> {
        let b = &self.facts.body;
        if !b.local_decls.iter().any(|d| d.ty.is_ref()) {
            return Ok(Instructions::default());
        }
        let table = self
            .facts
            .location_table
            .as_ref()
            .ok_or(bad(0, "locations"))?;
        let dates: BTreeMap<_, _> = self
            .path
            .iter()
            .enumerate()
            .map(|(i, &loc)| (table.mid_index(loc), i + 1))
            .collect();
        let named = self
            .outline
            .vars
            .iter()
            .enumerate()
            .filter_map(|(slot, v)| {
                b.local_decls[v.local]
                    .ty
                    .is_ref()
                    .then_some((slot, v.local.index()))
            })
            .collect();
        let mut uses = BTreeMap::<usize, Vec<usize>>::new();
        for &(l, p) in &raw.var_used_at {
            if let Some(&d) = dates.get(&p) {
                if b.local_decls[l].ty.is_ref() {
                    uses.entry(l.index()).or_default().push(d);
                }
            }
        }
        for dates in uses.values_mut() {
            dates.sort_unstable();
            dates.dedup();
        }
        let mut pointers = Vec::new();
        let mut keep = |l: Local, defined, from| {
            pointers.push(Pointer {
                local: l.index(),
                slot: self.outline.named(l),
                defined,
                from,
                used: None,
            })
        };
        for l in b.args_iter().filter(|&l| b.local_decls[l].ty.is_ref()) {
            keep(l, 0, Source::Parameter);
        }
        let mut switches = vec![];
        let mut storage = BTreeMap::new();
        let mut elements = BTreeMap::new();
        for (i, &loc) in self.path.iter().enumerate() {
            let block = &b[loc.block];
            let ordinary =
                |l: Local| b.local_decls[l].ty.is_ref() && !self.formats.private.contains_key(&l);
            if let Some(s) = block.statements.get(loc.statement_index) {
                if let S::StorageDead(l) = s.kind {
                    if let Some(slot) = self.outline.named(l) {
                        if matches!(b.local_decls[l].ty.kind(), rustc_middle::ty::Ref(_, _, m) if m.is_mut())
                            && storage.insert(slot, (i + 1, s.source_info.span)).is_some()
                        {
                            return Err(bad(i, "repeated pointer storage end"));
                        }
                    }
                }
                let S::Assign(a) = &s.kind else { continue };
                if let Rvalue::Use(Operand::Copy(p)) = a.1 {
                    if matches!(p.projection.as_ref(), [mir::PlaceElem::Deref])
                        && ordinary(p.local)
                        && self.outline.named(p.local).is_none()
                        && !self.formats.private.contains_key(&a.0.local)
                    {
                        let destination = a.0.as_local().ok_or(bad(i, "element destination"))?;
                        let slot = self.outline.named(destination);
                        if elements
                            .insert(p.local.index(), (i + 1, slot, s.source_info.span))
                            .is_some()
                        {
                            return Err(bad(i, "repeated element copy"));
                        }
                    }
                }
                // A write to *p uses p. It never defines p.
                if !a.0.projection.is_empty() || !ordinary(a.0.local) {
                    continue;
                }
                let from = match &a.1 {
                    Rvalue::Ref(_, _, p)
                        if p.projection.is_empty()
                            && ordinary(p.local)
                            && self.outline.named(p.local).is_none() =>
                    {
                        Source::Saved(p.local.index())
                    }
                    Rvalue::Ref(_, _, p)
                        if p.projection.is_empty()
                            || self.outline.named(p.local).is_some()
                                && self.facts.borrow_set.location_map().contains_key(&loc) =>
                    {
                        Source::Borrow((!p.projection.is_empty()).then_some(p.local.index()))
                    }
                    Rvalue::Ref(_, _, p) => Source::Reborrow(p.local.index()),
                    Rvalue::Use(Operand::Copy(p))
                        if matches!(p.projection.as_ref(), [mir::PlaceElem::Deref]) =>
                    {
                        Source::Element(p.local.index())
                    }
                    Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) => {
                        Source::Local(p.local.index())
                    }
                    Rvalue::Use(Operand::Constant(_)) => Source::Literal,
                    _ => return Err(bad(i, "reference assignment")),
                };
                keep(a.0.local, i + 1, from);
            } else if matches!(block.terminator().kind, T::SwitchInt { .. }) {
                let next = self.path.get(i + 1).ok_or(bad(i, "missing arm"))?;
                let candidate = b[next.block].statements.is_empty()
                    && matches!(b[next.block].terminator().kind, T::FalseEdge { .. });
                switches.push([i + 1, i + 1 + usize::from(candidate)]);
            } else if let T::Call {
                call_source,
                args,
                destination,
                ..
            } = &block.terminator().kind
            {
                if !destination.projection.is_empty() || !ordinary(destination.local) {
                    continue;
                }
                let from = if matches!(call_source, mir::CallSource::OverloadedOperator)
                    && args.len() == 1
                {
                    let [arg] = &args[..] else {
                        return Err(bad(i, "conversion operand"));
                    };
                    let supplied = arg
                        .node
                        .place()
                        .ok_or(bad(i, "conversion input"))?
                        .local
                        .index();
                    let target = b.local_decls[destination.local].ty;
                    if matches!(target.kind(),rustc_middle::ty::Ref(_,t,_) if t.is_slice()) {
                        Source::Slice(supplied)
                    } else {
                        Source::Conversion(supplied)
                    }
                } else {
                    Source::Call
                };
                keep(destination.local, i + 1, from);
            }
        }
        // A use and a definition in one instruction refer to the old
        // and new value, respectively. Keep the entire use ledger so a
        // reader can check each installation against its own interval.
        let mut next = BTreeMap::new();
        for p in pointers.iter_mut().rev() {
            let limit = next.insert(p.local, p.defined).unwrap_or(self.path.len());
            p.used = uses.get(&p.local).and_then(|dates| {
                let count = dates.partition_point(|&d| d <= limit);
                dates[..count].last().copied().filter(|&d| d > p.defined)
            });
        }
        let intervals = self
            .outline
            .intervals
            .iter()
            .map(|v| [v.start, v.next.start])
            .collect();
        let braces = self
            .outline
            .vars
            .iter()
            .enumerate()
            .filter_map(|(slot, v)| Some((slot, v.initializer_close?)))
            .collect();
        Ok(Instructions {
            switches,
            storage,
            braces,
            parts: parts.to_vec(),
            intervals,
            path: self.path.iter().copied().map(position).collect(),
            points: self.points.to_vec(),
            pointers,
            elements,
            named,
            uses,
        })
    }
}
