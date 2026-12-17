//! One successful ? can have two marks. The value is prepared on
//! the Continue leg, but a later argument can still return early.
//! Prove the flow backwards from the eventual call or return slot.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    fn success_path(
        &self,
        goal: &SuccessGoal,
        p: Place<'tcx>,
        at: Location,
        parts: &mut Vec<Component>,
        path: &mut Vec<Location>,
    ) -> Option<()> {
        if path.len() > 24 {
            return None;
        }
        let def = self.prior(p, at)?;
        if path.contains(&def) {
            return None;
        }
        path.push(def);
        if def == goal.read {
            return Some(());
        }
        let r = if self.raw.mir.steps.get(&loc(def))?.vec_list {
            let TerminatorKind::Call { destination, .. } = self.term(def)? else {
                return None;
            };
            if *destination != p || !matches!(self.store_origin(def)?, StoreOrigin::Vector { .. }) {
                return None;
            }
            let list = self.vector_array(def)?;
            path.extend([list.pass, list.build]);
            &self.assignment(list.build)?.1
        } else {
            let (out, r) = self.assignment(def)?;
            if *out != p {
                return None;
            }
            r
        };
        match r {
            Rvalue::Ref(r,BorrowKind::Shared,q)
                if q.projection[..]==[ProjectionElem::Deref]
                    && matches!(r.kind(),ty::ReVar(_))
                    && matches!(self.mir.local_decls[q.local].ty.kind(),ty::Ref(_,_,m) if !m.is_mut())
                    && self.follow_reborrow(self.prior(Place::from(q.local),def)?,Place::from(q.local))==Some(def) =>
            {
                self.success_path(goal,Place::from(q.local),def,parts,path)
            }
            // The success value itself moved into the local. A method
            // called on that value can take a fresh mutable reborrow.
            // Prove that specific activation and the reaching definition.
            Rvalue::Ref(r,BorrowKind::Mut { .. },q)
                if q.projection[..]==[ProjectionElem::Deref]
                    && matches!(r.kind(),ty::ReVar(_))
                    && matches!(self.mir.local_decls[q.local].ty.kind(),ty::Ref(_,_,m) if m.is_mut())
                    && goal.call.is_some() && parts.is_empty() && !goal.copy
                    && self.prior(Place::from(q.local),def)==Some(goal.read)
                    && self.follow_reborrow(goal.read,Place::from(q.local))==Some(def) =>
            {
                self.success_path(goal,Place::from(q.local),def,parts,path)
            }
            Rvalue::Use(input) => {
                self.passing(input)?;
                self.success_path(goal, input.place()?, def, parts, path)
            }
            Rvalue::Aggregate(k, ops) => {
                for (i, op) in ops.iter().enumerate() {
                    let Some(value) = op.place() else { continue };
                    self.passing(op)?;
                    let (n, m) = (parts.len(), path.len());
                    parts.push(self.component(k, i, ops.len())?);
                    if self
                        .success_path(goal, value, *path.last()?, parts, path)
                        .is_some()
                    {
                        return Some(());
                    }
                    parts.truncate(n);
                    path.truncate(m);
                }
                None
            }
            _ => None,
        }
    }

    fn success(&self, g: &SuccessGoal) -> Option<(Delivery, Vec<Location>)> {
        let (initial, Rvalue::Use(op)) = self.assignment(g.read)? else {
            return None;
        };
        let slot = op.place()?;
        let mode = self.passing(op)?;
        if g.source != PlaceId::new(self.tcx, slot)
            || !self.question_slots.contains(&slot.local)
            || mode != if g.copy { Pass::Copy } else { Pass::Move }
            || initial.as_local().is_none()
        {
            return None;
        }
        let (origin, mut defs) = self.desugared_item(slot, g.read)?;
        let mut candidates = vec![];
        if let Some(at) = g.call {
            let TerminatorKind::Call { args, target, .. } = self.term(at)? else {
                return None;
            };
            for (i, arg) in args.iter().enumerate() {
                if let Some((j, normal)) = g.arrival {
                    if i != j
                        || target.map(|b| b.start_location()) != Some(normal)
                        || !self.real_edge(at, normal)
                    {
                        continue;
                    }
                }
                let Some(p) = arg.node.place() else { continue };
                let mut path = vec![at];
                let mut parts = vec![];
                if self.success_path(g, p, at, &mut parts, &mut path).is_none() {
                    continue;
                }
                self.passing(&arg.node)?;
                let recipient = self.parameter_target(at, i)?;
                candidates.push((recipient, parts, path));
            }
        } else {
            if g.arrival.is_some() {
                return None;
            }
            for &at in self.definitions.get(&RETURN_PLACE)? {
                let Some((out, rv)) = self.assignment(at) else {
                    continue;
                };
                let ops = match rv {
                    Rvalue::Use(op) => vec![(op, None)],
                    Rvalue::Aggregate(k, ops) => ops
                        .iter()
                        .enumerate()
                        .filter_map(|(i, o)| Some((o, Some(self.component(k, i, ops.len())?))))
                        .collect(),
                    _ => continue,
                };
                for (input, part) in ops {
                    let Some(p) = input.place() else { continue };
                    let mut path = vec![at];
                    let mut parts: Vec<_> = part.into_iter().collect();
                    if at != g.read && self.success_path(g, p, at, &mut parts, &mut path).is_none()
                    {
                        continue;
                    }
                    self.passing(input)?;
                    let mut dest = self.receiving_place(*out)?;
                    let root = dest.id.clone();
                    for c in &parts {
                        c.project(&mut dest.id, &mut dest.name)
                    }
                    dest.components = parts.clone();
                    dest.ty = self.category(slot.ty(self.mir, self.tcx).ty);
                    candidates.push((Recipient::Binding { root, dest }, parts, path));
                }
            }
        }
        if candidates.len() != 1 {
            return None;
        }
        let (destination, components, mut path) = candidates.pop()?;
        let reborrow = path.iter().find(|&&point| matches!(self.assignment(point),
            Some((_,Rvalue::Ref(_,BorrowKind::Mut{..},_))))).map(|p|format!("{p:?}"));
        path.extend(defs.iter().copied());
        path.reverse();
        let parcel = Parcel::Success {
            arrow: g.arrow,
            local: g.source.clone(),
            arrival: g.arrival.map(|(_, n)| format!("{n:?}")),
        };
        Some((
            Delivery {
                or_pattern: None,
                reborrow,
                origin,
                destination,
                components,
                parcel: Some(parcel),
                mode,
                read: g.read,
                definitions: std::mem::take(&mut defs),
                operand: Some(0),
                input: Some(g.source.clone()),
                selector: None,
                binding_read: None,
                same_arm: false,
                extracted: false,
                selection: vec![],
                source_side: g.arrival.is_none(),
                receipt: false,
            },
            path,
        ))
    }

    pub(super) fn successes(
        &self,
        w: &Unplaced,
        extra: &mut marks::Extra<'_>,
        out: &mut Vec<Proven>,
    ) {
        for g in &w.successes {
            let Some((d, route)) = self.success(g) else {
                continue;
            };
            let (at, kind, label) = match (&d.destination, g.arrival, g.call) {
                (Recipient::Argument { callee, .. }, Some(_), Some(at)) => {
                    (at, "fn", callee.clone())
                }
                (_, None, _) => (g.read, "dot", "the success value from ?".into()),
                _ => continue,
            };
            let mut domain = w.base.clone();
            let Some(node) =
                extra.reserve(domain.body.def_index(), at, g.row, kind, "delivery", label)
            else {
                continue;
            };
            domain.mark = MarkRef::Operand(at);
            let cut = Cut::At(at);
            domain.witness = MarkWitness::Point(cut);
            let arm = self.branch(at);
            let evidence = route
                .iter()
                .map(|&x| format!("{x:?} {}", self.raw.mir.steps[&loc(x)].stmt))
                .collect::<Vec<_>>()
                .join(" → ");
            out.push(Proven {
                execution:Default::default(),
                node,
                domain,
                fact: Fact::Handoff {
                    delivery: Box::new(d),
                },
                route,
                order: (0, 3, g.arrow),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                context: vec![cut],
                evidence,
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
