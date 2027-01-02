//! Index a resolved invocation by its own instructions on the
//! ordinary path. Storage and potential drops still go through
//! replay. Only a proved box allocation and forward are private.
mod boxed;

use super::Invocation;
use crate::steps::{
    lowered::{self, invocation},
    Check, File, Kind,
    Reason::*,
    Site, Span, TyCtxt,
};
use rustc_middle::{
    mir::{self, Body, Local, Location, Operand, StatementKind as S, TerminatorKind as T},
    ty::{self, Ty},
};
use rustc_span::{BytePos, Spanned, Symbol};
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::steps) enum Arm {
    Empty(ty::UserTypeAnnotationIndex),
    List {
        allocation: ty::UserTypeAnnotationIndex,
        alloc: Location,
        store: Location,
        forward: Location,
    },
    Repeat {
        element: Kind,
        initialization: crate::steps::history::Initialization,
    },
}

pub(in crate::steps) struct Creation {
    pub invocation: Invocation,
    pub site: Site,
    pub path: Site,
    pub to: Local,
    pub result: Kind,
    pub arm: Arm,
}

#[derive(Default)]
pub(in crate::steps) struct Program {
    pub calls: BTreeMap<Location, Creation>,
    pub support: BTreeSet<Location>,
    /// Every private instruction and storage marker must occur on
    /// exactly the visits on which the constructor returns.
    visits: BTreeMap<Location, Location>,
    pub scratch: BTreeSet<Local>,
    pub boxes: BTreeSet<Local>,
    pub private: BTreeSet<Location>,
    pub arrays: BTreeMap<Location, Location>,
}

struct Function<'a, 'tcx> {
    id: rustc_hir::def_id::DefId,
    params: ty::GenericArgsRef<'tcx>,
    args: &'a [Spanned<Operand<'tcx>>],
    to: Local,
    result: Ty<'tcx>,
    annotation: Option<ty::UserTypeAnnotationIndex>,
}

struct Reader<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    inv: Invocation,
}

impl<'a, 'tcx> Reader<'a, 'tcx> {
    fn same(&self, a: Ty<'tcx>, b: Ty<'tcx>) -> bool {
        self.tcx.erase_and_anonymize_regions(a) == self.tcx.erase_and_anonymize_regions(b)
    }

    fn function(&self, loc: Location) -> Check<Function<'a, 'tcx>> {
        let b = self.body;
        let at = b.source_info(loc).span;
        let bad = (Call, at);
        let T::Call {
            func: Operand::Constant(c),
            args,
            destination,
            fn_span,
            target: Some(_),
            call_source: mir::CallSource::Normal,
            ..
        } = &b[loc.block].terminator().kind
        else {
            return Err(bad);
        };
        let ty::FnDef(id, params) = *c.const_.ty().kind() else {
            return Err(bad);
        };
        if b.terminator_loc(loc.block) != loc
            || id.is_local()
            || self.tcx.crate_name(id.krate).as_str() != "alloc"
            || [at, c.span, *fn_span]
                .iter()
                .any(|s| s.ctxt().outer_expn() != self.inv.id)
            || !destination.projection.is_empty()
        {
            return Err(bad);
        }
        if let Some(index) = c.user_ty {
            let a = b.user_type_annotations.get(index).ok_or(bad)?;
            if a.span != c.span
                || !self.same(a.inferred_ty, c.const_.ty())
                || !matches!(a.user_ty.value.kind, ty::UserTypeKind::TypeOf(d, _) if d == id)
            {
                return Err(bad);
            }
        }
        let to = destination.local;
        let result = b.local_decls[to].ty;
        let sig = self
            .tcx
            .fn_sig(id)
            .instantiate(self.tcx, params)
            .skip_norm_wip()
            .skip_binder();
        if !self.same(sig.output(), result)
            || sig.inputs().len() != args.len()
            || sig
                .inputs()
                .iter()
                .zip(args)
                .any(|(&t, arg)| !self.same(t, arg.node.ty(&b.local_decls, self.tcx)))
        {
            return Err(bad);
        }
        Ok(Function {
            id,
            params,
            args,
            to,
            result,
            annotation: c.user_ty,
        })
    }

    // All non-immediates must be moves from distinct unnamed slots.
    // The first read at the public name determines copy versus move.
    fn input(&self, op: &Operand<'tcx>, slots: &mut BTreeSet<Local>) -> Check<()> {
        let b = self.body;
        match op {
            Operand::Move(p)
                if p.projection.is_empty()
                    && p.local.index() > b.arg_count
                    && !b.local_decls[p.local].is_user_variable()
                    && slots.insert(p.local) =>
            {
                Ok(())
            }
            Operand::Constant(c)
                if c.user_ty.is_none()
                    && !c.span.from_expansion()
                    && ((lowered::scalar(self.tcx, c.const_.ty()).is_some()
                        && c.const_.try_to_scalar_int().is_some())
                        || (matches!(c.const_.ty().kind(), ty::Ref(_, text, m) if text.is_str() && !m.is_mut())
                            && matches!(
                                c.const_,
                                mir::Const::Val(mir::ConstValue::Slice { .. }, _)
                            ))) =>
            {
                Ok(())
            }
            _ => Err((UnsupportedOperand, self.inv.span)),
        }
    }

    fn read(
        &self,
        file: &File,
        program: &mut Program,
        operations: &[Location],
        bangs: &mut BTreeSet<BytePos>,
        slots: &mut BTreeSet<Local>,
    ) -> Check<()> {
        let tcx = self.tcx;
        let inv = self.inv;
        let bad = (Call, inv.span);
        let (&end, prefix) = operations.split_last().ok_or(bad)?;
        let f = self.function(end)?;
        let tokens = invocation::Tokens::envelope(file, inv.span)?;
        if !bangs.remove(&tokens.bang) {
            return Err((Expansion, inv.span));
        }
        let result = lowered::classify(tcx, file, f.result, inv.span)?;
        let ty::Adt(d, params) = *f.result.kind() else {
            return Err(bad);
        };
        if !tcx.is_diagnostic_item(rustc_span::sym::Vec, d.did()) {
            return Err(bad);
        }
        let item = params.type_at(0);
        let is = |name| tcx.get_diagnostic_item(Symbol::intern(name)) == Some(f.id);
        let arm = match (prefix, f.args) {
            ([], [])
                if tokens.empty()
                    && is("vec_new")
                    && matches!(f.params.as_slice(),[t] if t.as_type().is_some_and(|v|self.same(v,item)))
                    && crate::steps::call_types::ordinary(tcx, f.id, f.params).is_some_and(
                        |call| {
                            call.shape.inputs().is_empty()
                                && self.same(call.shape.output(), f.result)
                        },
                    ) =>
            {
                Arm::Empty(f.annotation.ok_or(bad)?)
            }
            ([], [value, count])
                if is("vec_from_elem")
                    && !tokens.empty()
                    && f.annotation.is_none()
                    && f.params.len() == 1
                    && self.same(f.params.type_at(0), item) =>
            {
                self.input(&value.node, slots)?;
                self.input(&count.node, slots)?;
                Arm::Repeat {
                    element: lowered::classify(tcx, file, item, inv.span)?,
                    initialization: super::repeat::initialization(tcx, f.params.type_at(0))
                        .ok_or(bad)?,
                }
            }
            (&[alloc, store, forward], [arg])
                if is("box_assume_init_into_vec_unsafe")
                    && !tokens.empty()
                    && f.annotation.is_none()
                    && f.params.len() == 2
                    && self.same(f.params.type_at(0), item) =>
            {
                let n = f.params.const_at(1).try_to_target_usize(tcx).ok_or(bad)?;
                let allocation = self.boxed(
                    [alloc, store, forward],
                    &arg.node,
                    (item, n),
                    program,
                    slots,
                )?;
                program.arrays.insert(store, end);
                Arm::List {
                    allocation,
                    alloc,
                    store,
                    forward,
                }
            }
            _ => return Err(bad),
        };
        let op = Creation {
            invocation: inv,
            site: file.written(inv.span)?,
            path: tokens.path,
            to: f.to,
            result,
            arm,
        };
        if self.body.local_decls[f.to]
            .source_info
            .span
            .from_expansion()
        {
            self.scratch(f.to, program)?;
        }
        if program.calls.insert(end, op).is_some() {
            return Err(bad);
        }
        Ok(())
    }

    fn scratch(&self, l: Local, program: &mut Program) -> Check<()> {
        let d = &self.body.local_decls[l];
        if l.index() <= self.body.arg_count
            || d.is_user_variable()
            || d.source_info.span.ctxt().outer_expn() != self.inv.id
            || !program.scratch.insert(l)
        {
            return Err((Expansion, self.inv.span));
        }
        Ok(())
    }
}

impl Program {
    pub(in crate::steps) fn allocating(&self, at: Location) -> Option<&Creation> {
        let op = &self.calls[self.visits.get(&at)?];
        matches!(op.arm, Arm::List { alloc, .. } if alloc == at).then_some(op)
    }

    pub(in crate::steps) fn invocation(&self, at: Location) -> Option<Site> {
        self.visits.get(&at).map(|call| self.calls[call].site)
    }

    pub(in crate::steps) fn parts(&self) -> impl Iterator<Item = (Location, Location)> + '_ {
        self.visits.iter().map(|(&at, &call)| (at, call))
    }
    pub(in crate::steps) fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        file: &File,
        body: &Body<'tcx>,
        normal: &[usize],
        paths: &crate::steps::Paths<Vec<usize>>,
        bangs: &mut BTreeSet<BytePos>,
    ) -> Check<Self> {
        let mut program = Self::default();
        if bangs.is_empty() {
            return Ok(program);
        }
        let mut groups = BTreeMap::new();
        let mut path = Vec::new();
        for &n in normal {
            let block = mir::BasicBlock::from_usize(n);
            let bb = &body[block];
            for statement_index in 0..=bb.statements.len() {
                let loc = Location {
                    block,
                    statement_index,
                };
                path.push(loc);
                let at = body.source_info(loc).span;
                if !at.from_expansion() {
                    continue;
                }
                let Some(inv) = invocation::vector(tcx, at)? else {
                    continue;
                };
                let (reader, ops) = groups
                    .entry((inv.span.lo(), inv.span.hi()))
                    .or_insert_with(|| (Reader { tcx, body, inv }, vec![]));
                if reader.inv.id != inv.id {
                    return Err((Expansion, at));
                }
                match bb.statements.get(statement_index).map(|s| &s.kind) {
                    Some(S::StorageLive(_) | S::StorageDead(_)) => (),
                    // An autoref of the completed vector inherits
                    // its generated span. The ordinary loan and
                    // storage readers must still claim it.
                    Some(S::Assign(pair)) if matches!(pair.1, mir::Rvalue::Ref(..)) => (),
                    None if matches!(bb.terminator().kind, T::Drop { .. }) => (),
                    _ => ops.push(loc),
                }
            }
        }
        let mut slots = BTreeMap::new();
        for (_, (reader, ops)) in groups {
            let mut inputs = BTreeSet::new();
            reader.read(file, &mut program, &ops, bangs, &mut inputs)?;
            for l in inputs {
                if slots.insert(l, reader.inv.id).is_some() {
                    return Err((UnsupportedOperand, reader.inv.span));
                }
            }
        }
        let ways = lowered::visits(body, paths);
        program.storage(body, &path, slots, &ways)?;
        let calls = program
            .calls
            .iter()
            .map(|(&call, c)| (c.invocation.id, call))
            .collect::<std::collections::HashMap<_, _>>();
        for loc in path {
            let span = body.source_info(loc).span;
            let owner = match body[loc.block]
                .statements
                .get(loc.statement_index)
                .map(|s| &s.kind)
            {
                Some(S::StorageLive(l) | S::StorageDead(l)) if program.scratch.contains(l) => {
                    body.local_decls[*l].source_info.span.ctxt().outer_expn()
                }
                _ if program.calls.contains_key(&loc)
                    || program.support.contains(&loc)
                    || program.private.contains(&loc)
                    || program.arrays.contains_key(&loc) =>
                {
                    span.ctxt().outer_expn()
                }
                _ => continue,
            };
            let call = *calls.get(&owner).ok_or((Expansion, span))?;
            // StorageLive belongs to the whole call. The deaths of
            // a scratch can partition those visits at a later test.
            // storage has checked their disjoint union.
            if ways[loc.block.index()] != ways[call.block.index()]
                && matches!(body[loc.block].statements.get(loc.statement_index).map(|s| &s.kind),
                    Some(S::StorageDead(l)) if program.scratch.contains(l))
            {
                continue;
            }
            program.visits.insert(loc, call);
        }
        Ok(program)
    }
}

#[cfg(test)]
#[test]
fn each_zero_input_call_must_belong_to_its_own_invocation() {
    crate::steps::compiler_test::with_compiler("15/empty_vectors", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "two")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let original = &facts.body;
        let text = file.snippet(file.written(original.span).unwrap());
        let bangs: BTreeSet<_> = text
            .match_indices('!')
            .map(|(i, _)| original.span.lo() + BytePos(i as u32))
            .collect();
        let accepts = |body| {
            let mut unresolved = bangs.clone();
            Program::read(
                tcx,
                &file,
                &body,
                chain.normal.single().unwrap(),
                &chain.normal,
                &mut unresolved,
            )
            .is_ok()
                && unresolved.is_empty()
        };
        assert!(accepts(original.clone()));
        assert_eq!(chain.vectors.calls.len(), 2);
        let markers = chain
            .vectors
            .parts()
            .filter_map(|(at, _)| {
                let stmt = original[at.block].statements.get(at.statement_index)?;
                matches!(stmt.kind, S::StorageDead(_)).then_some(at)
            })
            .collect::<Vec<_>>();
        assert_eq!(markers.len(), 2);
        let mut kept = chain.normal.single().unwrap().clone();
        let end = markers
            .iter()
            .find(|p| chain.vectors.calls.keys().all(|q| p.block != q.block))
            .unwrap();
        kept.retain(|&n| n != end.block.index());
        let short = crate::steps::Paths::straight(kept);
        let (why, span) =
            lowered::same_visits(original, &short, chain.vectors.parts()).unwrap_err();
        assert_eq!(why, Call);
        assert!(markers
            .iter()
            .any(|&dead| dead.block == end.block && original.source_info(dead).span == span));
        let locations: Vec<_> = chain.vectors.calls.keys().copied().collect();
        let (first, second) = (locations[0], locations[1]);
        let a = &chain.vectors.calls[&first];
        let b = &chain.vectors.calls[&second];
        assert_ne!(a.path, b.path);
        assert_ne!(a.invocation.id, b.invocation.id);
        let other = original[second.block].terminator();
        let T::Call {
            func: Operand::Constant(g),
            fn_span: other_fn,
            ..
        } = &other.kind
        else {
            panic!()
        };
        for change in [
            "statement",
            "callee",
            "function",
            "annotation",
            "output",
            "storage",
        ] {
            let mut body = original.clone();
            let t = body.basic_blocks.as_mut_preserves_cfg()[first.block].terminator_mut();
            let T::Call {
                func: Operand::Constant(f),
                fn_span,
                destination,
                ..
            } = &mut t.kind
            else {
                panic!()
            };
            match change {
                "statement" => t.source_info.span = other.source_info.span,
                "callee" => f.span = g.span,
                "function" => *fn_span = *other_fn,
                "annotation" => f.user_ty = g.user_ty,
                "output" => destination.local = b.to,
                "storage" => {
                    body.local_decls[a.to].source_info.span =
                        body.local_decls[b.to].source_info.span
                }
                _ => unreachable!(),
            }
            assert!(!accepts(body), "accepted {change}");
        }
    });
}
