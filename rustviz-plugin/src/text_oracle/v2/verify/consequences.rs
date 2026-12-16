//! A transfer arrow does not say what happened to its source. Prove
//! consumption independently, including moves into compiler temporaries.
use super::*;
use crate::row_space::RowOf;
use rustc_middle::mir::visit::{NonMutatingUseContext, PlaceContext, Visitor};
use rustc_middle::ty::TypeVisitableExt;

#[derive(Default)]
struct Reads(BTreeSet<(Location, Local)>);
impl<'tcx> Visitor<'tcx> for Reads {
    fn visit_place(&mut self, p: &Place<'tcx>, cx: PlaceContext, at: Location) {
        if matches!(
            cx,
            PlaceContext::NonMutatingUse(NonMutatingUseContext::Move)
        ) {
            if let Some(l) = p.as_local() {
                self.0.insert((at, l));
            }
        }
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A macro may move the input into an internal local and
    // immediately lend it to a call. Prove the original move and
    // both reaching definitions. The macro, never the inner helper,
    // is the source-level recipient of the owned value.
    fn expansion_input(&self, at: Location, source: &Named) -> Option<(Delivery, Vec<Location>)> {
        let site = self.expansion_site(at)?;
        let (slot, Rvalue::Use(Operand::Move(q))) = self.assignment(at)? else {
            return None;
        };
        if PlaceId::new(self.tcx, *q) != source.id
            || !self.mir.local_decls[slot.as_local()?]
                .source_info
                .span
                .from_expansion()
        {
            return None;
        }
        let mut found = None;
        for &borrow in self
            .reachable
            .range(at..)
            .take_while(|x| x.block == at.block)
        {
            let Some((ptr, Rvalue::Ref(r, BorrowKind::Shared, from))) = self.assignment(borrow)
            else {
                continue;
            };
            if from != slot
                || !matches!(r.kind(), ty::ReVar(_))
                || self.definitions.get(&from.local)?.as_slice() != [at]
                || self.exposed.contains(&from.local)
                || self.straight(at, borrow).is_none()
                || self.mir[at.block].statements[at.statement_index + 1..borrow.statement_index]
                    .iter()
                    .any(|s| {
                        !matches!(
                            s.kind,
                            StatementKind::FakeRead(_)
                                | StatementKind::StorageLive(_)
                                | StatementKind::Nop
                        )
                    })
                || self.expansion_site(borrow)?.expansion != site.expansion
            {
                continue;
            }
            let call = self.mir.terminator_loc(borrow.block);
            let Some(TerminatorKind::Call { args, .. }) = self.term(call) else {
                continue;
            };
            if self.expansion_site(call)?.expansion != site.expansion
                || self.prior(*ptr, call) != Some(borrow)
            {
                continue;
            }
            for (i, arg) in args
                .iter()
                .enumerate()
                .filter(|(_, a)| a.node.place() == Some(*ptr))
            {
                self.passing(&arg.node)?;
                if found.is_some() {
                    return None;
                }
                found = Some((
                    Delivery {
                        origin: ItemOrigin::Binding {
                            place: source.clone(),
                            mode: Pass::Move,
                        },
                        destination: Recipient::Argument {
                            slot: i,
                            callee: format!("{}!", site.mac),
                        },
                        read: at,
                        operand: Some(0),
                        mode: Pass::Move,
                        input: Some(source.id.clone()),
                        source_side: true,
                        receipt: false,
                        extracted: false,
                        components: vec![],
                        definitions: vec![],
                        parcel: None,
                        selector: None,
                        selection: vec![],
                        binding_read: None,
                        same_arm: false,
                        reborrow: None,
                        or_pattern: None,
                    },
                    vec![at, borrow, call],
                ));
            }
        }
        found
    }

    pub(super) fn consequences(
        &self,
        w: &Unplaced,
        md: &MoveData<'tcx>,
        extra: &mut marks::Extra<'_>,
        out: &mut Vec<Proven>,
    ) {
        let mut reads = Reads::default();
        reads.visit_body(self.mir);
        for (at, local) in reads.0 {
            if !self.reachable.contains(&at) || self.mir[at.block].is_cleanup {
                continue;
            }
            let decl = &self.mir.local_decls[local];
            let ty = self.tcx.erase_and_anonymize_regions(decl.ty);
            let typing = self.mir.typing_env(self.tcx);
            if !decl.is_user_variable()
                || decl.source_info.span.from_expansion()
                || self.tcx.type_is_copy_modulo_regions(typing, ty)
            {
                continue;
            }
            if !self.mir.var_debug_info.iter().any(|dbg|!dbg.source_info.span.from_expansion() &&
                matches!(dbg.value,VarDebugInfoContents::Place(p) if p.as_local()==Some(local))) { continue }
            let Some(source) = self.named(Place::from(local)) else {
                continue;
            };
            let Some(&m) = md.loc_map[at]
                .iter()
                .find(|&&i| md.move_paths[md.moves[i].path].place.as_local() == Some(local))
            else {
                continue;
            };
            let span = self.mir.source_info(at).span;
            if span.is_dummy() {
                continue;
            }
            let row = self.tcx.row_of(span.source_callsite()).0;
            let Some(node) = extra.reserve(
                w.base.body.def_index(),
                at,
                row,
                "dot",
                "consumed",
                source.name.clone(),
            ) else {
                continue;
            };
            let dest = self.assignment(at).and_then(|(dst, r)| {
                matches!(r,Rvalue::Use(Operand::Move(p)) if p.as_local()==Some(local))
                    .then_some(dst)
            });
            let replaced = dest.is_some_and(|d| d.as_local() == Some(local));
            let recipient = dest
                .filter(|p| p.local != local)
                .and_then(|p| self.named(*p));
            let macro_name = self.expansion_site(at).map(|m| m.mac);
            let (expansion_input, route) = macro_name
                .as_ref()
                .and_then(|_| self.expansion_input(at, &source))
                .map_or_else(|| (None, vec![at]), |(d, r)| (Some(Box::new(d)), r));
            let mut domain = w.base.clone();
            domain.mark = MarkRef::Operand(at);
            domain.witness = MarkWitness::Point(Cut::At(at));
            let arm = self.branch(at);
            out.push(Proven {
                node,
                domain,
                arm,
                cue: arm.and_then(|(a, b)| self.cue(a, b)),
                fact: Fact::Consumed {
                    source,
                    recipient,
                    resource: ty.needs_drop(self.tcx, typing) && !ty.has_param(),
                    mutable: decl.mutability.is_mut(),
                    replaced,
                    macro_name,
                    expansion_input,
                },
                order: (0, 1, 1),
                route,
                context: vec![Cut::At(at)],
                evidence: format!("{m:?} at {at:?}: non-Copy move of {local:?}, {ty:?}"),
                both: None,
                expansion: None,
                capture: None,
                departure: None,
                last_read: None,
                approach: None,
                contrast: None,
            });
        }
    }
}
