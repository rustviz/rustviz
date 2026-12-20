//! Follow an incoming resource to the actual store after an indexed
//! replacement. The old drop and the new input are two distinct facts.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Rust evaluates the right hand side first. Every step from the
    // producer to the store must carry the very same scratch value.
    fn incoming_element(
        &self,
        input: Place<'tcx>,
        at: Location,
        dest: &mut Named,
    ) -> Option<(ItemOrigin, Vec<Location>)> {
        let producer = self.prior(input, at)?;
        if self.consumer(producer, input) != Some(at) {
            return None;
        }
        let (value, read, defs) = match self.assignment(producer) {
            Some((p, Rvalue::Aggregate(kind, args))) => {
                // A single field can be traced all the way to its
                // final component without calling the field the struct.
                let Operand::Move(value) = args.iter().next()? else {
                    return None;
                };
                if args.len() != 1
                    || *p != input
                    || !value
                        .ty(self.mir, self.tcx)
                        .ty
                        .needs_drop(self.tcx, self.mir.typing_env(self.tcx))
                {
                    return None;
                }
                let field = self.component(kind, 0, 1)?;
                if !matches!(field, Component::Field { .. } | Component::Tuple(_)) {
                    return None;
                }
                field.project(&mut dest.id, &mut dest.name);
                dest.components.push(field);
                dest.ty = self.category(value.ty(self.mir, self.tcx).ty);
                let def = self.prior(*value, producer)?;
                if self.consumer(def, *value) != Some(producer) {
                    return None;
                }
                (*value, def, vec![def, producer])
            }
            _ => (input, producer, vec![producer]),
        };
        let origin =
            if let Some((dst, Rvalue::Use(op @ Operand::Move(src)))) = self.assignment(read) {
                if *dst != value
                    || self.passing(op)? != Pass::Move
                    || self.shadowed.contains(&src.local)
                    || !self.names.contains_key(&src.local)
                    || src
                        .projection
                        .iter()
                        .any(|e| !matches!(e, ProjectionElem::Field(..)))
                {
                    return None;
                }
                ItemOrigin::Binding {
                    place: self.named(*src)?,
                    mode: Pass::Move,
                }
            } else {
                let (call, slot) = self.from_call(read)?;
                if slot != value {
                    return None;
                }
                call
            };
        Some((origin, defs))
    }

    pub(in super::super) fn element_delivery(
        &self,
        write: &mut Proven,
        existing: &[Proven],
    ) -> Option<Proven> {
        // ReplacedElement already proves the standard Vec<..>/usize
        // IndexMut, its unique successful return, the replacement Drop
        // on exactly *destination, and that Drop's normal store.
        let Fact::IndirectWrite {
            slot,
            anchor,
            via: WriteRoute::ReplacedElement { drop, .. },
            replaced: None,
        } = &write.fact
        else {
            return None;
        };
        let &[issue, call, old, store] = write.route() else {
            return None;
        };
        let TerminatorKind::Call {
            call_source: CallSource::OverloadedOperator,
            args,
            destination,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let (target, Rvalue::Use(Operand::Move(input))) = self.assignment(store)? else {
            return None;
        };
        let (_, Rvalue::Ref(_, BorrowKind::Mut { .. }, owner)) = self.assignment(issue)? else {
            return None;
        };
        if *drop != old
            || !self.names.contains_key(&owner.local)
            || owner
                .projection
                .iter()
                .any(|e| !matches!(e, ProjectionElem::Deref | ProjectionElem::Field(..)))
            || destination.as_local() != Some(target.local)
            || slot != &PlaceId::new(self.tcx, *target)
            || self.shadowed.contains(&anchor.id.local)
            || anchor.name.contains(' ')
        {
            return None;
        }
        // A scratch *destination has no column. Keep the receipt on
        // the collection's dot, using the end of this very IndexMut
        // loan on the normal edge out of the store. A nearby access
        // to the same collection cannot provide this attachment.
        let issue_id = format!("{issue:?}");
        let mut releases = existing.iter().filter(|p| {
            p.domain.body == write.domain.body
                && matches!(p.domain.mark, MarkRef::DotEffect(_))
                && matches!(p.domain.witness, MarkWitness::Edge(at,to)
                    if at == store && self.real_edge(at,to))
                && matches!(&p.fact, Fact::End { loan, .. }
                    if loan.issue == issue_id && loan.source.id == anchor.id)
        });
        let release = releases.next()?;
        if releases.next().is_some() {
            return None;
        }
        let index = self.index_operand(&args.get(1)?.node, call)?;
        let label = format!("{}[{index}]", anchor.name.trim_start_matches('*'));
        let mut dest = self.name_projection(*target, target.projection.len(), label)?;
        let (origin, mut route) = self.incoming_element(*input, store, &mut dest)?;
        let read = *route.first()?;
        // Evaluation of the RHS precedes the index, even when the
        // indexed assignment later unwinds. State what it supplies
        // and leave the actual replacement at its own witness.
        self.run(read, issue)?;
        let (cut, mode, source, operand, receipt) = match &origin {
            ItemOrigin::Binding { place, .. } => (
                Cut::At(read),
                Pass::Move,
                Some(place.id.clone()),
                Some(0),
                false,
            ),
            ItemOrigin::Call { normal, .. } => {
                (Cut::OnEdge(read, *normal), Pass::ByValue, None, None, true)
            }
            _ => return None,
        };
        let mut domain = write.domain.clone();
        domain.mark = MarkRef::Operand(read);
        domain.witness = match cut {
            Cut::OnEdge(at, normal) => MarkWitness::Edge(at, normal),
            _ => MarkWitness::Point(cut),
        };
        route.extend([issue, call, old, store]);
        let evidence = route
            .iter()
            .map(|&at| format!("{at:?} {}", self.raw.mir.steps[&loc(at)].stmt))
            .collect::<Vec<_>>()
            .join("; ");
        let delivery = Delivery {
            or_pattern: None,
            reborrow: None,
            binding_read: None,
            same_arm: false,
            selector: None,
            parcel: None,
            extracted: false,
            selection: vec![],
            origin,
            components: dest.components.clone(),
            destination: Recipient::Binding {
                root: slot.clone(),
                dest,
            },
            source_side: !receipt,
            receipt,
            mode,
            input: source,
            operand,
            read,
            definitions: vec![],
        };
        let arm = self.branch(read);
        // Use the already bound effect's visit for both preparations
        // and replacements. Stage 5 is the end. Keep the input at
        // stage 3 and the replacement at stage 4 on each visit, even
        // when two assignments have the same physical dot.
        let (visit, 5, slot) = release.order else {
            return None;
        };
        write.node = release.node;
        write.order = (visit, 4, slot);
        Some(Proven {
            node: release.node,
            domain,
            execution: Default::default(),
            fact: Fact::Handoff {
                delivery: Box::new(delivery),
            },
            route,
            evidence,
            order: (visit, 3, slot),
            arm,
            cue: arm.and_then(|(x, y)| self.cue(x, y)),
            context: vec![cut],
            both: None,
            expansion: None,
            capture: None,
            departure: None,
            last_read: None,
            approach: None,
            contrast: None,
        })
    }
}
