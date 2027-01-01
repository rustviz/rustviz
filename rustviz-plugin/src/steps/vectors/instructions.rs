//! Recover the vector invocation from the actual callee at a
//! normal-path terminator. A generated scratch retains the same
//! expansion mark from its declaration through its defining call.
use super::Invocation;
use crate::steps::{
    lowered::{self, invocation},
    Check, File, Kind,
    Reason::*,
    Site, TyCtxt,
};
use rustc_middle::{
    mir::{self, Body, Local, Location, Operand, StatementKind as S, TerminatorKind as T},
    ty,
};
use rustc_span::BytePos;
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::steps) struct Creation {
    pub invocation: Invocation,
    pub site: Site,
    pub path: Site,
    pub to: Local,
    pub result: Kind,
    pub annotation: ty::UserTypeAnnotationIndex,
}

#[derive(Default)]
pub(in crate::steps) struct Program {
    pub calls: BTreeMap<Location, Creation>,
    // Each generated live marker to the one defining call and end.
    pub storage: BTreeMap<Location, (Location, Location)>,
    pub scratch: BTreeSet<Local>,
}

impl Program {
    pub(in crate::steps) fn parts(&self) -> impl Iterator<Item = (Location, Location)> + '_ {
        self.calls.keys().map(|&call| (call, call)).chain(
            self.storage
                .iter()
                .flat_map(|(&start, &(call, end))| [(start, call), (end, call)]),
        )
    }

    pub(in crate::steps) fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        file: &File,
        body: &Body<'tcx>,
        normal: &[usize],
        bangs: &mut BTreeSet<BytePos>,
    ) -> Check<Self> {
        let mut program = Self::default();
        if bangs.is_empty() {
            return Ok(program);
        }
        let mut waiting = BTreeMap::new();
        let mut ready = BTreeMap::new();
        for &n in normal {
            let bb = mir::BasicBlock::from_usize(n);
            let block = &body[bb];
            for (statement_index, stmt) in block.statements.iter().enumerate() {
                let loc = Location {
                    block: bb,
                    statement_index,
                };
                let at = stmt.source_info.span;
                match stmt.kind {
                    S::StorageLive(l) if at.from_expansion() => {
                        let Some(inv) = invocation::vector(tcx, at)? else {
                            continue;
                        };
                        let decl = &body.local_decls[l];
                        if l.index() <= body.arg_count
                            || decl.is_user_variable()
                            || decl.source_info.span.ctxt().outer_expn() != inv.id
                            || !program.scratch.insert(l)
                            || waiting.insert(l, (inv.id, loc)).is_some()
                        {
                            return Err((Expansion, at));
                        }
                    }
                    S::StorageDead(l) if program.scratch.contains(&l) => {
                        let (start, call) = ready.remove(&l).ok_or((UnsupportedStatement, at))?;
                        if program.storage.insert(start, (call, loc)).is_some() {
                            return Err((UnsupportedStatement, at));
                        }
                    }
                    _ => (),
                }
            }
            let t = block.terminator();
            let at = t.source_info.span;
            if !at.from_expansion() {
                continue;
            }
            let Some(inv) = invocation::vector(tcx, at)? else {
                continue;
            };
            let T::Call {
                func: Operand::Constant(c),
                args,
                destination,
                fn_span,
                target: Some(_),
                call_source: mir::CallSource::Normal,
                ..
            } = &t.kind
            else {
                return Err((Call, at));
            };
            let to = destination.local;
            let decl = &body.local_decls[to];
            let ty::FnDef(id, params) = *c.const_.ty().kind() else {
                return Err((Call, at));
            };
            let annotation = c.user_ty.ok_or((Call, at))?;
            let a = body
                .user_type_annotations
                .get(annotation)
                .ok_or((Call, at))?;
            if !args.is_empty()
                || !destination.projection.is_empty()
                || c.span.ctxt().outer_expn() != inv.id
                || fn_span.ctxt().outer_expn() != inv.id
                || a.span != c.span
                || a.inferred_ty != c.const_.ty()
                || !matches!(a.user_ty.value.kind,ty::UserTypeKind::TypeOf(d,_) if d == id)
                || !lowered::container(tcx, body, id, params, args, decl.ty)
            {
                return Err((Call, at));
            }
            if decl.source_info.span.from_expansion() {
                let (id, start) = waiting.remove(&to).ok_or((Expansion, at))?;
                if id != inv.id || ready.insert(to, (start, body.terminator_loc(bb))).is_some() {
                    return Err((Expansion, at));
                }
            }
            let tokens = invocation::Tokens::empty(file, inv.span)?;
            if !bangs.remove(&tokens.bang) {
                return Err((Expansion, inv.span));
            }
            let op = Creation {
                invocation: inv,
                site: file.written(inv.span)?,
                path: tokens.path,
                to,
                result: lowered::classify(tcx, file, decl.ty, at)?,
                annotation,
            };
            if program.calls.insert(body.terminator_loc(bb), op).is_some() {
                return Err((Call, at));
            }
        }
        if !waiting.is_empty() || !ready.is_empty() {
            return Err((UnsupportedStatement, body.span));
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
                &mut unresolved,
            )
            .is_ok()
                && unresolved.is_empty()
        };
        assert!(accepts(original.clone()));
        assert_eq!(chain.vectors.calls.len(), 2);
        assert_eq!(chain.vectors.storage.len(), 2);
        // Keep all calls and both live markers but take away
        // the block containing the private StorageDead markers.
        // The topological list alone would still match.
        let mut kept = chain.normal.single().unwrap().clone();
        let end = chain
            .vectors
            .storage
            .values()
            .map(|&(_, end)| end)
            .find(|p| chain.vectors.calls.keys().all(|c| c.block != p.block))
            .unwrap();
        kept.retain(|&block| block != end.block.index());
        let short = crate::steps::Paths::straight(kept);
        let (why, span) =
            lowered::same_visits(original, &short, chain.vectors.parts()).unwrap_err();
        assert_eq!(why, Call);
        assert!(chain
            .vectors
            .storage
            .values()
            .any(|&(_, dead)| dead.block == end.block && original.source_info(dead).span == span));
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
