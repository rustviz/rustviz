//! A formatting tuple carries several independent regions. Follow
//! each field through its own reborrow and constructor before the
//! record array joins their demands. Private loans have no event.
use super::{bad, calls, position, Check, PoloniusInput, Regions, Walk, Witness};
use crate::steps::{
    formatting::instructions::{Expansion, Pack, Role},
    history::{Action::*, *},
};
use rustc_middle::{
    mir::{self, Local, Location, Operand, Rvalue, StatementKind as S, TerminatorKind as T},
    ty::{self, TyCtxt},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Held {
    pub start: usize,
    pub until: usize,
    pub index: usize,
    // Public addresses (and their inner paths) can span a
    // statement break. The array and private scalars cannot
    // constrain any name at that break.
    pub by: Option<Holder>,
}

impl Held {
    pub fn live(&self, step: usize) -> bool {
        self.start < step && step <= self.until
    }
}

#[derive(Debug, Serialize)]
pub(in crate::steps) struct Proof {
    pub(in crate::steps) call: Id,
    pub(in crate::steps) sink: [usize; 2],
    formal: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) array: Option<Witness>,
    /// One private address per producing call, even for repeated placeholders.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) scalars: BTreeMap<Id, Witness>,
    transfers: Vec<Transfer>,
}

#[derive(Debug, Serialize)]
struct Transfer {
    at: [usize; 2],
    into: usize,
    path: Vec<usize>,
}

// Just the edges at the instruction that really fills each local.
// A sibling argument or a later use cannot witness this transfer.
struct Storage {
    // Demand every producer and the sink for each package reached
    // on this walk. A sibling package supplies neither.
    reached: BTreeSet<usize>,
    steps: BTreeMap<Location, usize>,
    definitions: BTreeMap<Local, Location>,
    slots: BTreeMap<Local, Vec<usize>>,
    constraints: BTreeMap<Location, Regions>,
}

impl Storage {
    fn read<'tcx>(
        w: &Walk<'_, 'tcx>,
        tcx: TyCtxt<'tcx>,
        raw: &PoloniusInput,
        regions: &Regions,
    ) -> Check<Self> {
        let b = &w.facts.body;
        let table = w.facts.location_table.as_ref().ok_or(bad(0, "locations"))?;
        let mut slots = BTreeMap::new();
        let reached = w
            .path
            .iter()
            .filter_map(|loc| w.formats.steps.get(loc).map(|&(i, _)| i))
            .collect::<BTreeSet<_>>();
        for (&l, id) in &w.formats.private {
            if !reached.contains(id) {
                continue;
            }
            let mut fields = vec![];
            tcx.for_each_free_region(&b.local_decls[l].ty, |r| fields.push(vid(r)));
            let fields = fields.into_iter().collect::<Check<Vec<_>>>()?;
            let actual: BTreeSet<_> = fields.iter().copied().collect();
            if !regions
                .locals
                .range((l, 0)..=(l, usize::MAX))
                .map(|&(_, v)| v)
                .eq(actual)
            {
                return Err(bad(0, "format use regions"));
            }
            slots.insert(l, fields);
        }
        let mut definitions = BTreeMap::new();
        let mut steps = BTreeMap::new();
        let mut at = BTreeMap::new();
        for (i, &loc) in w.path.iter().enumerate() {
            if !w.formats.steps.contains_key(&loc) {
                continue;
            }
            steps.insert(loc, i);
            let block = &b[loc.block];
            let dest = match block.statements.get(loc.statement_index).map(|s| &s.kind) {
                Some(S::Assign(a)) => a.0.local,
                None => match &block.terminator().kind {
                    T::Call { destination, .. } => destination.local,
                    _ => continue,
                },
                _ => continue,
            };
            if slots.contains_key(&dest) {
                if definitions.insert(dest, loc).is_some() {
                    return Err(bad(i, "repeated format producer"));
                }
                at.insert(table.mid_index(loc).as_usize(), loc);
            }
        }
        if definitions.len() != slots.len() {
            return Err(bad(0, "missing format producer"));
        }
        let mut constraints = BTreeMap::<Location, Regions>::new();
        for &(a, b, p) in &raw.subset_base {
            if let Some(&loc) = at.get(&p.as_usize()) {
                constraints
                    .entry(loc)
                    .or_default()
                    .edges
                    .entry(a.as_usize())
                    .or_default()
                    .insert(b.as_usize());
            }
        }
        Ok(Self {
            reached,
            steps,
            definitions,
            slots,
            constraints,
        })
    }

    fn link(&self, proof: &mut Proof, dest: Local, from: usize, to: usize) -> Check<()> {
        let &loc = self
            .definitions
            .get(&dest)
            .ok_or(bad(0, "unknown format local"))?;
        let path = self
            .constraints
            .get(&loc)
            .and_then(|graph| graph.path(from, to))
            .filter(|path| path.len() > 1)
            .ok_or(bad(self.steps[&loc], "format transfer"))?;
        proof.transfers.push(Transfer {
            at: position(loc),
            into: dest.index(),
            path,
        });
        Ok(())
    }

    fn fields(&self, local: Local) -> Check<&[usize]> {
        self.slots
            .get(&local)
            .map(Vec::as_slice)
            .ok_or(bad(0, "format fields"))
    }

    fn one(&self, local: Local) -> Check<usize> {
        let &[r] = self.fields(local)? else {
            return Err(bad(0, "format record region"));
        };
        Ok(r)
    }

    // A tuple or reference-to-array transfer keeps both the outer
    // and the inner region, in order. Only a maker can join them.
    fn copy(&self, proof: &mut Proof, dest: Local, from: &[usize]) -> Check<()> {
        let to = self.fields(dest)?;
        if from.len() != to.len() {
            return Err(bad(0, "format arity"));
        }
        for (&a, &b) in from.iter().zip(to) {
            self.link(proof, dest, a, b)?;
        }
        Ok(())
    }
}

fn vid(r: ty::Region<'_>) -> Check<usize> {
    let ty::ReVar(v) = r.kind() else {
        return Err(bad(0, "format region"));
    };
    Ok(v.as_usize())
}

fn literal(ty: ty::Ty<'_>) -> Check<usize> {
    let ty::Ref(r, _, mir::Mutability::Not) = *ty.kind() else {
        return Err(bad(0, "format literal"));
    };
    vid(r)
}

impl Storage {
    // The inherent Arguments lifetime, used for the result by both
    // constructors and for all three input regions by new.
    fn package(
        &self,
        b: &mir::Body<'_>,
        proof: &mut Proof,
        args: Local,
        literal_only: bool,
    ) -> Check<usize> {
        let at = self.definitions[&args];
        let T::Call {
            func: Operand::Constant(f),
            args: operands,
            ..
        } = &b[at.block].terminator().kind
        else {
            return Err(bad(0, "packaging call"));
        };
        let ty::FnDef(_, params) = *f.const_.ty().kind() else {
            return Err(bad(0, "Arguments constructor"));
        };
        let life = vid(params
            .first()
            .and_then(|p| p.as_region())
            .ok_or(bad(0, "Arguments lifetime"))?)?;
        self.link(proof, args, life, self.one(args)?)?;
        if literal_only {
            let Operand::Constant(value) = &operands[0].node else {
                return Err(bad(0, "literal argument"));
            };
            // UniversalRegionsBuilder::build creates 'static first.
            self.link(proof, args, literal(value.const_.ty())?, 0)?;
        }
        Ok(life)
    }

    fn records(&self, proof: &mut Proof, op: &Expansion, p: &Pack) -> Check<()> {
        let mut tuple = vec![];
        let mut fields = vec![];
        let layout = self.fields(p.tuple)?;
        for input in &op.addresses {
            let from = self.fields(input.local)?;
            let to = layout
                .get(tuple.len()..tuple.len() + from.len())
                .ok_or(bad(0, "tuple field regions"))?;
            for (&a, &b) in from.iter().zip(to) {
                self.link(proof, p.tuple, a, b)?;
            }
            tuple.extend_from_slice(to);
            fields.push(to);
        }
        if tuple != layout || p.makers.len() != op.format.records.len() {
            return Err(bad(0, "format tuple"));
        }
        for (record, &(reference, dest)) in op.format.records.iter().zip(&p.makers) {
            let field = fields.get(record.argument).ok_or(bad(0, "format field"))?;
            self.copy(proof, reference, field)?;
            let made = self.one(dest)?;
            // Even from_usize has the formal lifetime of its input.
            for &r in self.fields(reference)? {
                self.link(proof, dest, r, made)?;
            }
            self.link(proof, p.array, made, self.one(p.array)?)?;
        }
        Ok(())
    }

    fn combine(
        &self,
        b: &mir::Body<'_>,
        proof: &mut Proof,
        p: &Pack,
        args: Local,
        life: usize,
        array_issue: usize,
    ) -> Check<()> {
        let [bytes, template] = p.template;
        let at = self.definitions[&bytes];
        let S::Assign(a) = &b[at.block].statements[at.statement_index].kind else {
            return Err(bad(0, "format template"));
        };
        let Rvalue::Use(Operand::Constant(c)) = &a.1 else {
            return Err(bad(0, "format bytes"));
        };
        self.link(proof, bytes, literal(c.const_.ty())?, self.one(bytes)?)?;
        self.copy(proof, template, self.fields(bytes)?)?;
        self.link(proof, args, self.one(template)?, life)?;

        let [direct, borrowed] = p.references;
        self.copy(proof, direct, &[array_issue, self.one(p.array)?])?;
        self.copy(proof, borrowed, self.fields(direct)?)?;
        for &r in self.fields(borrowed)? {
            self.link(proof, args, r, life)?;
        }
        Ok(())
    }
}

impl<'tcx> Walk<'_, 'tcx> {
    pub(super) fn formatting(
        &mut self,
        tcx: TyCtxt<'tcx>,
        h: &mut History,
        raw: &PoloniusInput,
        regions: &Regions,
        issues: &BTreeSet<(usize, usize, usize)>,
    ) -> Check<usize> {
        let program = self.formats;
        if program.calls.is_empty() {
            return Ok(0);
        }
        let slots = Storage::read(self, tcx, raw, regions)?;
        let table = self
            .facts
            .location_table
            .as_ref()
            .ok_or(bad(0, "locations"))?;
        let b = &self.facts.body;
        let edges = calls::terminal_edges(raw);
        let mut hidden = BTreeSet::new();
        for (id, op) in program.calls.iter().enumerate() {
            if !slots.reached.contains(&id) {
                continue;
            }
            let &until = slots.steps.get(&op.sink).ok_or(bad(0, "missing sink"))?;
            if program.steps.get(&op.sink) != Some(&(id, Role::Consume)) {
                return Err(bad(until, "wrong format consumer"));
            }
            let call = self
                .events(until)
                .find(
                    |&k| matches!(h.events[k].action,Call{path,format:Some(_),..} if path==op.path),
                )
                .ok_or(bad(until, "format sink"))?;
            let Call { args, .. } = &h.events[call].action else {
                unreachable!()
            };
            if args.len() != op.addresses.len()
                || args.is_empty() != op.pack.is_none()
                || !args.is_empty()
                    && !self
                        .events(until)
                        .any(|k| matches!(h.events[k].action,Complete{call:c} if c==call))
            {
                return Err(bad(until, "format operands"));
            }
            let inputs = args
                .iter()
                .map(|a| match *a {
                    Input::From(k) => Ok(k),
                    _ => Err(bad(until, "format input")),
                })
                .collect::<Check<Vec<_>>>()?;
            let &(point, formal) = edges
                .get(&slots.one(op.arguments)?)
                .ok_or(bad(until, "format formal"))?;
            if point != table.mid_index(op.sink).as_usize() {
                return Err(bad(until, "format sink edge"));
            }
            let mut proof = Proof {
                call,
                sink: position(op.sink),
                formal,
                array: None,
                scalars: BTreeMap::new(),
                transfers: vec![],
            };
            let life = slots.package(b, &mut proof, op.arguments, op.pack.is_none())?;
            if let Some(p) = &op.pack {
                for (j, (input, k)) in op.addresses.iter().zip(inputs).enumerate() {
                    let at = slots.definitions[&input.local];
                    let start = slots.steps[&at];
                    if program.steps.get(&at) != Some(&(id, Role::Address(j))) || start >= until {
                        return Err(bad(start, "format address"));
                    }
                    // A field through &T has an edge but no new
                    // issue. Through &mut T add just one issue, with
                    // the original trail as its parent. In either
                    // case the tuple contains a single region for
                    // this argument, unlike formatting r itself.
                    let base = b.local_decls[input.source].ty;
                    if input.field.is_some() && base.is_ref() {
                        let S::Assign(a) = &b[at.block].statements[at.statement_index].kind else {
                            return Err(bad(start, "projected format address"));
                        };
                        let Rvalue::Ref(r, mir::BorrowKind::Shared, place) = a.1 else {
                            return Err(bad(start, "projected format Ref"));
                        };
                        let outer = vid(r)?;
                        let ty::Ref(_, _, m) = *base.kind() else {
                            unreachable!()
                        };
                        let c = self
                            .carriers
                            .at(input.source, start)
                            .ok_or(bad(start, "no format base"))?;
                        if !self.events(start).contains(&k)
                            || place.local != input.source
                            || !place.is_indirect()
                            || c.first > start
                        {
                            return Err(bad(start, "format reborrow source"));
                        }
                        slots.link(&mut proof, input.local, c.region, outer)?;
                        slots.copy(&mut proof, input.local, &[outer])?;
                        let mut available =
                            self.origins.get(&input.source).cloned().unwrap_or_default();
                        let grants = if m.is_mut() {
                            let (index, via, event) = self.reserve(tcx, h, start, issues)?;
                            if event != Some(k) || via != outer {
                                return Err(bad(start, "projected format issue"));
                            }
                            available.insert(index);
                            vec![k]
                        } else {
                            if self.facts.borrow_set.location_map().contains_key(&at)
                                || self.pointer_read(
                                    h,
                                    start,
                                    input.source,
                                    Mode::Share,
                                    input.field.as_ref().map(|s| s.index),
                                )? != Some(k)
                            {
                                return Err(bad(start, "unexpected issue through shared base"));
                            }
                            c.origin.issues(&h.shared.results).to_vec()
                        };
                        let by = Some(Holder::Argument { operand: k, call });
                        self.packed.extend(available.iter().map(|&index| Held {
                            start,
                            until,
                            index,
                            by,
                        }));
                        self.last_operand.record(call, k, &available);
                        if !grants.is_empty() {
                            if h.shared
                                .arguments
                                .insert(
                                    k,
                                    Waiting {
                                        issues: grants,
                                        call,
                                    },
                                )
                                .is_some()
                            {
                                return Err(bad(start, "duplicate projected operand"));
                            }
                            self.evidence.arguments.insert(k, input.local.index());
                        }
                        continue;
                    }
                    let (index, outer, event) = self.reserve(tcx, h, start, issues)?;
                    let by = event.map(|operand| Holder::Argument { operand, call });
                    self.packed.push(Held {
                        start,
                        until,
                        index,
                        by,
                    });
                    let events = self.events(start);
                    if program.scalars.contains_key(&input.source) {
                        // The public event supplies the result. The
                        // following private loan is of that scalar
                        // only, with no path to a caller's slot.
                        if event.is_some()
                            || !events.is_empty()
                            || events.start != k + 1
                            || !hidden.insert(index)
                            || proof
                                .scalars
                                .insert(
                                    k,
                                    Witness {
                                        index,
                                        reserve: position(at),
                                        owner: None,
                                    },
                                )
                                .is_some()
                        {
                            return Err(bad(start, "format scalar issue"));
                        }
                        slots.copy(&mut proof, input.local, &[outer])?;
                        continue;
                    }
                    if event != Some(k) || !events.contains(&k) {
                        return Err(bad(start, "format issue"));
                    }
                    self.last_operand.record(call, k, &[index]);
                    let mut from = vec![outer];
                    let mut needed = vec![k];
                    if b.local_decls[input.source].ty.is_ref() {
                        let c = self
                            .carriers
                            .at(input.source, start)
                            .ok_or(bad(start, "format source"))?;
                        if c.receipt != Some(h.shared.loans[&k].receipt) || c.first > start {
                            return Err(bad(start, "format receipt"));
                        }
                        from.push(c.region);
                        needed.extend(c.origin.issues(&h.shared.results));
                        if let Some(all) = self.origins.get(&input.source) {
                            self.packed.extend(all.iter().map(|&index| Held {
                                start,
                                until,
                                index,
                                by,
                            }));
                            self.last_operand.record(call, k, all);
                        }
                    }
                    slots.copy(&mut proof, input.local, &from)?;
                    if h.shared
                        .arguments
                        .insert(
                            k,
                            Waiting {
                                call,
                                issues: needed,
                            },
                        )
                        .is_some()
                    {
                        return Err(bad(start, "duplicate format input"));
                    }
                    self.evidence.arguments.insert(k, input.local.index());
                }
                slots.records(&mut proof, op, p)?;
                let start = slots.steps[&p.borrow];
                let (index, array_issue, event) = self.reserve(tcx, h, start, issues)?;
                if event.is_some()
                    || slots.definitions[&p.references[0]] != p.borrow
                    || start >= until
                    || !hidden.insert(index)
                {
                    return Err(bad(start, "format array issue"));
                }
                self.packed.push(Held {
                    start,
                    until,
                    index,
                    by: None,
                });
                proof.array = Some(Witness {
                    index,
                    reserve: position(p.borrow),
                    owner: None,
                });
                slots.combine(b, &mut proof, p, op.arguments, life, array_issue)?;
            }
            self.evidence.formatting.push(proof);
        }
        Ok(hidden.len())
    }
}

#[test]
fn formatting_needs_every_private_loan_and_each_argument_path() {
    use super::{prove, Error, Machine};
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("12/borrowed", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "copies")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut machine = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        let mut h = machine.trace().unwrap();
        let raw = machine.facts.input_facts.as_deref().unwrap();
        let good = prove(&machine, raw, &mut h).unwrap();
        let p = &good.formatting[0];
        let mut check = |broken: &PoloniusInput| {
            h.shared = Shared::default();
            let error = prove(&machine, broken, &mut h).unwrap_err();
            let Error::Loan { reason, .. } = error else {
                panic!("{error:?}")
            };
            reason
        };
        let mut no_array = raw.clone();
        let hidden = p.array.as_ref().unwrap();
        no_array
            .loan_issued_at
            .retain(|&(_, l, _)| l.as_usize() != hidden.index);
        assert_eq!(check(&no_array), "issue facts");
        let mut no_sink = raw.clone();
        no_sink
            .subset_base
            .retain(|&(_, to, _)| to.as_usize() != p.formal);
        assert_eq!(check(&no_sink), "format formal");
        // Keep both public operands, all loans and the global graph.
        // Move just one transfer at a time to the wrong instruction.
        let wrong = raw.cfg_edge[0].0;
        assert!(!p.transfers.is_empty());
        for link in &p.transfers {
            for edge in link.path.windows(2) {
                let mut broken = raw.clone();
                let found = broken
                    .subset_base
                    .iter_mut()
                    .find(|(from, to, _)| [from.as_usize(), to.as_usize()] == edge)
                    .unwrap();
                assert_ne!(found.2, wrong);
                found.2 = wrong;
                assert_eq!(check(&broken), "format transfer", "{link:?}");
            }
        }
        for &l in chain.formats.private.keys() {
            let mut lost = raw.clone();
            lost.var_used_at.retain(|&(k, _)| k != l);
            if lost.var_used_at != raw.var_used_at {
                assert_eq!(check(&lost), "MIR accesses");
            }
            let mut regions = raw.clone();
            regions.use_of_var_derefs_origin.retain(|&(k, _)| k != l);
            if regions.use_of_var_derefs_origin != raw.use_of_var_derefs_origin {
                assert_eq!(check(&regions), "format use regions");
            }
        }
    });
}

#[test]
fn two_format_calls_share_a_destination_but_never_a_package() {
    use super::{coverage, Error};
    use crate::steps::{compiler_test::with_compiler, lowered, replay, values, written};
    with_compiler("42/two_letters", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "letters")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let paths = values::evaluate(&f).unwrap();
        let mut code = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut proof = replay::check(tcx, &file, def, &f, &paths, &code).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let formats = &mut code.formats;
        assert_eq!(formats.calls.len(), 2);
        assert_eq!(formats.calls[0].to, formats.calls[1].to);
        // Offer each instruction to the other invocation in turn.
        // Even the private StorageDead and the generated Goto must
        // be charged to precisely the visits of the original sink.
        let mut storage = 0;
        let mut jumps = 0;
        for (at, (id, role)) in formats.steps.clone() {
            if let Some(s) = facts.body[at.block].statements.get(at.statement_index) {
                if matches!(s.kind, S::StorageLive(_) | S::StorageDead(_)) {
                    storage += 1;
                }
            }
            jumps += usize::from(role == Role::Leave);
            formats.steps.insert(at, (1 - id, role));
            let error =
                lowered::same_visits(&facts.body, &code.normal, formats.parts()).unwrap_err();
            assert_eq!(error.1, facts.body.source_info(at).span);
            formats.steps.insert(at, (id, role));
        }
        assert!(jumps > 0);
        assert_eq!(storage, 2 * formats.private.len());
        lowered::same_visits(&facts.body, &code.normal, formats.parts())
            .map_err(|e| e.0)
            .unwrap();

        let mut hidden = BTreeSet::new();
        for p in proof.iter() {
            let [print] = p.value.loans.formatting.as_slice() else {
                panic!()
            };
            assert!(hidden.insert(print.array.as_ref().unwrap().index));
        }
        for i in 0..2 {
            let array = proof.values_mut().nth(i).unwrap().loans.formatting[0]
                .array
                .take();
            assert!(matches!(
                coverage(tcx, &facts, &mut proof),
                Err(Error::Loan {
                    reason: "unvisited issue",
                    ..
                })
            ));
            proof.values_mut().nth(i).unwrap().loans.formatting[0].array = array;
        }
        coverage(tcx, &facts, &mut proof).unwrap();
    });
}

#[test]
fn each_formatted_scalar_needs_its_own_issue() {
    use super::{prove, Error, Machine};
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("everyday/printing_calls", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "label")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut machine = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        let mut h = machine.trace().unwrap();
        let raw = machine.facts.input_facts.as_deref().unwrap();
        let good = prove(&machine, raw, &mut h).unwrap();
        let computed = &good.formatting[0].scalars;
        assert_eq!(computed.len(), 2);
        // Leave the earlier borrow for len, the capture and the
        // array untouched. Remove only one private address.
        for value in computed.values() {
            let mut missing = raw.clone();
            missing
                .loan_issued_at
                .retain(|&(_, l, _)| l.as_usize() != value.index);
            assert_eq!(missing.loan_issued_at.len() + 1, raw.loan_issued_at.len());
            h.shared = Shared::default();
            assert!(matches!(
                prove(&machine, &missing, &mut h),
                Err(Error::Loan {
                    reason: "issue facts",
                    ..
                })
            ));
        }
    });
}
