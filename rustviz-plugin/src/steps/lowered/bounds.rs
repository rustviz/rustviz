//! Built-in indexing. The length and comparison are private. Pay for
//! them only at a bounds test whose successful edge reaches the *same*
//! pointer and saved index.
use super::*;
use mir::{Local, Location, PlaceElem as P, UnOp};

pub(in crate::steps) struct Access {
    pub base: Local,
    pub key: Local,
    pub observes: Location,
}

#[derive(Default)]
pub(in crate::steps) struct Bounds {
    pub support: BTreeSet<Location>,
    pub private: BTreeSet<Local>,
    pub access: BTreeMap<Location, Access>,
}

fn copy(o: &Operand<'_>) -> Option<Local> {
    match o {
        Operand::Copy(p) => p.as_local(),
        _ => None,
    }
}

fn moved(o: &Operand<'_>) -> Option<Local> {
    match o {
        Operand::Move(p) => p.as_local(),
        _ => None,
    }
}

pub(super) fn item<'tcx>(b: &Body<'tcx>, base: Local, key: Local) -> Option<Ty<'tcx>> {
    let d = &b.local_decls[base];
    let ty::Ref(_, slice, _) = *d.ty.kind() else {
        return None;
    };
    let ty::Slice(element) = *slice.kind() else {
        return None;
    };
    let index = &b.local_decls[key];
    ((d.is_user_variable() || (1..=b.arg_count).contains(&base.index()))
        && key.index() > b.arg_count
        && !index.is_user_variable()
        && index.ty.is_usize())
    .then_some(element)
}

// In a single basic block, find the definition of the needed private
// local. A unique definition and exactly the expected uses are required.
// Other statements can be present. No one may replace either input
// between observing the length and taking the element.
struct Test<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    b: &'a Body<'tcx>,
    counts: &'a [usize],
    bb: mir::BasicBlock,
    span: Span,
}

impl<'a, 'tcx> Test<'a, 'tcx> {
    fn definition(
        &self,
        local: Local,
        before: usize,
        count: usize,
    ) -> Option<(Location, &'a Rvalue<'tcx>)> {
        let decl = &self.b.local_decls[local];
        if local.index() <= self.b.arg_count
            || decl.is_user_variable()
            || self.counts[local.index()] != count
        {
            return None;
        }
        self.b[self.bb].statements[..before]
            .iter()
            .enumerate()
            .rev()
            .find_map(|(pos, s)| {
                let S::Assign(a) = &s.kind else { return None };
                (a.0.as_local() == Some(local) && s.source_info.span == self.span).then_some((
                    Location {
                        block: self.bb,
                        statement_index: pos,
                    },
                    &a.1,
                ))
            })
    }

    fn check(&self, result: &mut Bounds) -> Option<()> {
        let b = self.b;
        let at = b.terminator_loc(self.bb);
        let T::Assert {
            cond,
            expected: true,
            msg,
            target,
            ..
        } = &b[self.bb].terminator().kind
        else {
            return None;
        };
        let mir::AssertKind::BoundsCheck { len, index } = &**msg else {
            return None;
        };
        let test = moved(cond)?;
        let key = copy(index)?;
        let length = moved(len)?;
        let (lt, Rvalue::BinaryOp(mir::BinOp::Lt, args)) =
            self.definition(test, at.statement_index, 2)?
        else {
            return None;
        };
        if copy(&args.0) != Some(key)
            || copy(&args.1) != Some(length)
            || b.local_decls[test].ty != self.tcx.types.bool
            || b.local_decls[length].ty != self.tcx.types.usize
        {
            return None;
        }
        let (metadata, Rvalue::UnaryOp(UnOp::PtrMetadata, ptr)) =
            self.definition(length, lt.statement_index, 3)?
        else {
            return None;
        };
        let (base, first) = if let Some(base) = copy(ptr) {
            if !matches!(
                b.local_decls[base].ty.kind(),
                ty::Ref(_, _, mir::Mutability::Not)
            ) {
                return None;
            }
            (base, metadata)
        } else {
            let temp = moved(ptr)?;
            let (raw, Rvalue::RawPtr(mir::RawPtrKind::FakeForPtrMetadata, p)) =
                self.definition(temp, metadata.statement_index, 2)?
            else {
                return None;
            };
            let ty::Ref(_, slice, mir::Mutability::Mut) = *b.local_decls[p.local].ty.kind() else {
                return None;
            };
            if !matches!(p.projection.as_ref(), [P::Deref])
                || !matches!(*b.local_decls[temp].ty.kind(),ty::RawPtr(t,mir::Mutability::Not) if t==slice)
                || !result.private.insert(temp)
                || !result.support.insert(raw)
            {
                return None;
            }
            (p.local, raw)
        };
        item(b, base, key)?;
        let changes = |s: &mir::Statement<'_>| match &s.kind {
            S::Assign(a) => a.0.local == key || a.0.local == base,
            S::StorageLive(l) | S::StorageDead(l) => *l == base || *l == key,
            _ => false,
        };
        if b[self.bb].statements[first.statement_index + 1..]
            .iter()
            .any(changes)
        {
            return None;
        }
        let projection = |place: &Place<'tcx>| {
            place.local == base
                && matches!(place.projection.as_ref(), [P::Deref, P::Index(i)] if *i == key)
        };
        // The consuming copy can be the operand of the switch
        // itself. Its place mention is checked by the switch reader.
        let dest = &b[*target];
        let mut read = None;
        for (statement_index, s) in dest.statements.iter().enumerate() {
            if let S::Assign(a) = &s.kind {
                if let Rvalue::Use(Operand::Copy(p)) | Rvalue::Ref(_, _, p) = &a.1 {
                    if projection(p) {
                        read = Some(Location {
                            block: *target,
                            statement_index,
                        });
                        break;
                    }
                }
            }
            if changes(s) {
                return None;
            }
        }
        let read = read.or_else(|| {
            matches!(&dest.terminator().kind,
                T::SwitchInt { discr: Operand::Copy(p), .. } if projection(p)
            )
            .then(|| b.terminator_loc(*target))
        })?;
        if result
            .access
            .insert(
                read,
                Access {
                    base,
                    key,
                    observes: first,
                },
            )
            .is_some()
            || ![at, lt, metadata]
                .into_iter()
                .all(|p| result.support.insert(p))
        {
            return None;
        }
        Some(())
    }
}

pub(in crate::steps) fn read<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    normal: &[usize],
    counts: &[usize],
    paths: &Paths<Vec<usize>>,
) -> Check<Bounds> {
    let mut plan = Bounds::default();
    let mut visits = vec![];
    for &n in normal {
        let bb = mir::BasicBlock::from_usize(n);
        let t = b[bb].terminator();
        if let T::Assert {
            expected,
            target,
            ref msg,
            ..
        } = t.kind
        {
            if !expected && !matches!(**msg, mir::AssertKind::BoundsCheck { .. }) {
                continue;
            }
            let span = t.source_info.span;
            Test {
                tcx,
                b,
                counts,
                bb,
                span,
            }
            .check(&mut plan)
            .ok_or((Projection, span))?;
            visits.push((
                b.terminator_loc(bb),
                Location {
                    block: target,
                    statement_index: 0,
                },
            ));
        }
    }
    same_visits(b, paths, visits.into_iter())?;
    if !plan.access.is_empty() {
        // An index can live until the end of the surrounding macro.
        // Only its own verified private usize can have such an end.
        let mut indices = BTreeMap::new();
        for (&access, &Access { key, .. }) in &plan.access {
            let at = b.source_info(access).span;
            if indices.insert(key, at).is_some() {
                return Err((Projection, at));
            }
        }
        for &n in normal {
            let block = mir::BasicBlock::from_usize(n);
            for (statement_index, s) in b[block].statements.iter().enumerate() {
                let S::StorageDead(key) = s.kind else {
                    continue;
                };
                let Some(&read) = indices.get(&key) else {
                    continue;
                };
                let end = s.source_info.span;
                if end.from_expansion() {
                    if !end.source_callsite().contains(read) {
                        return Err((Expansion, end));
                    }
                    plan.support.insert(Location {
                        block,
                        statement_index,
                    });
                }
            }
        }
    }
    Ok(plan)
}

#[cfg(test)]
#[test]
fn the_test_and_the_copy_must_use_the_same_index() {
    use crate::steps::compiler_test::with_compiler;
    with_compiler("84/the_number_in_a_row", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "sum")
            .unwrap();
        let p = super::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let normal = p.normal.single().unwrap();
        let keys: Vec<_> = p.arithmetic.bounds.access.values().map(|a| a.key).collect();
        assert_eq!(keys.len(), 2);
        assert!(read(tcx, &facts.body, normal, &counts(&facts.body).1, &p.normal).is_ok());
        for change in ["test", "message", "comparison", "copy"] {
            let mut b = facts.body.clone();
            let mut changed = false;
            for block in b.basic_blocks.as_mut_preserves_cfg() {
                let T::Assert { msg, expected, .. } = &mut block.terminator_mut().kind else {
                    continue;
                };
                let mir::AssertKind::BoundsCheck {
                    index: Operand::Copy(index),
                    ..
                } = &mut **msg
                else {
                    continue;
                };
                if index.as_local() != Some(keys[1]) {
                    continue;
                }
                match change {
                    "message" => index.local = keys[0],
                    "test" => *expected = false,
                    "comparison" => {
                        for s in &mut block.statements {
                            if let S::Assign(a) = &mut s.kind {
                                if let Rvalue::BinaryOp(mir::BinOp::Lt, args) = &mut a.1 {
                                    args.0 = Operand::Copy(keys[0].into());
                                }
                            }
                        }
                    }
                    "copy" => {
                        let access = *p
                            .arithmetic
                            .bounds
                            .access
                            .iter()
                            .find(|(_, a)| a.key == keys[1])
                            .unwrap()
                            .0;
                        let S::Assign(a) = &mut b.basic_blocks.as_mut_preserves_cfg()[access.block]
                            .statements[access.statement_index]
                            .kind
                        else {
                            panic!()
                        };
                        let Rvalue::Use(Operand::Copy(place)) = &mut a.1 else {
                            panic!()
                        };
                        place.projection = tcx.mk_place_elems(&[P::Deref, P::Index(keys[0])]);
                    }
                    _ => unreachable!(),
                }
                changed = true;
                break;
            }
            assert!(changed, "no {change} in this program");
            assert!(
                read(tcx, &b, normal, &counts(&b).1, &p.normal).is_err(),
                "changed {change} accepted"
            );
        }
    });
}
