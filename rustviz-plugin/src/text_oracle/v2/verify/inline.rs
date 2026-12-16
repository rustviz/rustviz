//! A closure is a different compiler body. An outer-column note is
//! eligible only for the exact environment field populated from that
//! column, and speaks explicitly about execution *inside* the closure.
use super::*;
use rustc_hir::def_id::LocalDefId;

impl Compiler<'_, '_> {
    pub(super) fn capture(
        &self,
        outer: LocalDefId,
        column: Local,
        loan: LoanSite,
        at: Location,
    ) -> Option<CaptureProof> {
        let owner = self.mir.source.def_id().expect_local();
        if !self.raw.mir.closure_body || self.tcx.local_parent(owner) != outer {
            return None;
        }
        // Conditional body uses need a separate arm home. The outer
        // capture dot must not select any one invocation or inner arm.
        self.straight(START_BLOCK.start_location(), at)?;
        let (_, Rvalue::Ref(_, _, place)) = self.assignment(loan.issue?)? else {
            return None;
        };
        if place.local.index() != 1 {
            return None;
        }
        let env_ty = self.mir.local_decls[place.local].ty;
        let tail = if env_ty.is_ref() {
            let [ProjectionElem::Deref, tail @ ..] = &place.projection[..] else {
                return None;
            };
            tail
        } else {
            &place.projection[..]
        };
        let [ProjectionElem::Field(f, _), rest @ ..] = tail else {
            return None;
        };
        let field = f.index();
        let cap = self.tcx.closure_captures(owner).get(field)?;
        if !cap.place.projections.is_empty() {
            return None;
        }
        let indirect = matches!(cap.info.capture_kind, ty::UpvarCapture::ByRef(_));
        if indirect && rest != [ProjectionElem::Deref] || !indirect && !rest.is_empty() {
            return None;
        }
        let upper = &crate::portable::get_body_with_borrowck_facts(self.tcx, outer).body;
        if !upper.local_decls.get(column)?.is_user_variable() {
            return None;
        }
        let root = self.tcx.hir_name(cap.get_root_variable());
        // Reject ambiguous debug labels. Equality of labels does not
        // identify the outer place: the aggregate operand below must.
        let mut labels = upper.var_debug_info.iter().filter_map(|d| match d.value {
            VarDebugInfoContents::Place(p) if d.name == root => p.as_local(),
            _ => None,
        });
        if labels.next() != Some(column) || labels.next().is_some() {
            return None;
        }
        let mut entry = None;
        for (bb, block) in upper.basic_blocks.iter_enumerated() {
            for (i, stmt) in block.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &stmt.kind else {
                    continue;
                };
                let Rvalue::Aggregate(kind, ops) = &a.1 else {
                    continue;
                };
                let AggregateKind::Closure(id, ..) = **kind else {
                    continue;
                };
                if id != owner.to_def_id() {
                    continue;
                }
                if entry.is_some() || block.is_cleanup {
                    return None;
                }
                let operand = ops.iter().nth(field)?.place()?.as_local()?;
                let via_ref = if indirect {
                    // Single-stage, fresh scratch. Only other Ref
                    // assignments and storage markers may intervene.
                    if operand.index() <= upper.arg_count
                        || upper.local_decls[operand].is_user_variable()
                    {
                        return None;
                    }
                    let mut found = None;
                    for j in (0..i).rev() {
                        match &block.statements[j].kind {
                            StatementKind::StorageLive(l) | StatementKind::StorageDead(l)
                                if *l != operand => {}
                            StatementKind::Assign(b) if matches!(b.1, Rvalue::Ref(..)) => {
                                let q = b.0.as_local()?;
                                if q == operand {
                                    let Rvalue::Ref(_, _, source) = b.1 else {
                                        return None;
                                    };
                                    if source.as_local() != Some(column) {
                                        return None;
                                    }
                                    found = Some(format!(
                                        "{:?}",
                                        Location {
                                            block: bb,
                                            statement_index: j
                                        }
                                    ));
                                    break;
                                }
                                if q == column {
                                    return None;
                                }
                            }
                            _ => return None,
                        }
                    }
                    Some(found?)
                } else {
                    if operand != column {
                        return None;
                    }
                    None
                };
                let aggregate = format!(
                    "{:?}",
                    Location {
                        block: bb,
                        statement_index: i
                    }
                );
                entry = Some(CaptureProof {
                    outer: outer.local_def_index.as_u32(),
                    column: PlaceId::local(column),
                    field,
                    aggregate,
                    via_ref,
                    source: Named {
                        components: vec![],
                        id: PlaceId::new(self.tcx, *place),
                        name: format!("the captured {root}"),
                        ty: self.category(place.ty(self.mir, self.tcx).ty),
                    },
                });
            }
        }
        entry
    }
}

// The environment is constructed by the parent. Even when it is on
// the same line, an invocation of the child executes in another MIR
// body. If both need one hit target, give the inner occurrence its
// own mark, retaining the complete capture proof.
pub(in crate::text_oracle::v2) fn separate_frames(
    tcx: TyCtxt<'_>,
    ids: &BTreeMap<u32, LocalDefId>,
    proofs: &mut [Proven],
    extra: &mut marks::Extra<'_>,
) {
    use crate::row_space::RowOf;
    let mut owner = BTreeMap::new();
    let mut spoken = BTreeSet::new();
    for p in proofs {
        // An earlier arrow may already have taken this fact. Its
        // duplicate on the dot will not occupy the hit target.
        if !spoken.insert(p.key()) {
            continue;
        }
        let body = p.domain.body.def_index();
        if *owner.entry(p.node).or_insert(body) == body {
            continue;
        }
        let Some(c) = p.capture.as_ref() else {
            continue;
        };
        let Some(&id) = ids.get(&body) else { continue };
        let (at, cut) = match p.domain.witness {
            MarkWitness::Point(Cut::At(a)) => (a, Cut::At(a)),
            MarkWitness::Edge(a, b) => (a, Cut::OnEdge(a, b)),
            _ => continue,
        };
        let source = match &p.fact {
            Fact::Borrow { loan, .. }
            | Fact::End { loan, .. }
            | Fact::Reserve { loan, .. }
            | Fact::Activate { loan, .. } => &loan.source,
            _ => continue,
        };
        if c.source.id != source.id || tcx.local_parent(id).local_def_index.as_u32() != c.outer {
            continue;
        }
        let mir = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
        if mir.source.def_id() != id.to_def_id() {
            continue;
        }
        let row = tcx.row_of(mir.source_info(at).span.source_callsite()).0;
        let Some(n) = extra.reserve(body, at, row, "dot", "closure_body", source.name.clone())
        else {
            continue;
        };
        p.node = n;
        p.domain.mark = MarkRef::Operand(at);
        p.context = vec![cut];
    }
}
