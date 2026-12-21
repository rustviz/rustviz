//! One aggregate write can establish several different receipts.
//! Product paths run from outer destination to the exact input slot.
use super::*;
impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn elements(&self, proofs: &mut Vec<Proven>) {
        let mut extra = vec![];
        for p in proofs.iter() {
            let Fact::Store {
                dest,
                origin: Some(origin),
                ..
            } = &p.fact
            else {
                continue;
            };
            if !dest.id.projection.is_empty() {
                continue;
            }
            let Some(at) = p.delivery() else { continue };
            let (build, vector, route) = match origin {
                StoreOrigin::Aggregate {
                    form: Construction::Variant { .. } | Construction::Array,
                    constants: false,
                    ..
                } => (at, false, vec![at]),
                StoreOrigin::Vector { list: None, .. } => {
                    let Some(list) = self.vector_array(at) else {
                        continue;
                    };
                    (list.build, true, vec![list.build, list.pass, at])
                }
                _ => continue,
            };
            let mut work = vec![(build, Vec::new(), route)];
            while let Some((read, parts, path)) = work.pop() {
                if parts.len() >= 12 {
                    continue;
                }
                let Some((root, Rvalue::Aggregate(kind, ops))) = self.assignment(read) else {
                    continue;
                };
                if read == at && PlaceId::new(self.tcx, *root) != dest.id {
                    continue;
                }
                for (i, op) in ops.iter().enumerate() {
                    let Some(part) = self.component(kind, i, ops.len()) else {
                        continue;
                    };
                    let mut components = parts.clone();
                    components.push(part);
                    if let Some(local) = op.place().and_then(|place| place.as_local()) {
                        if let Some(&[def]) = self.definitions.get(&local).map(Vec::as_slice) {
                            if !path.contains(&def)
                                && matches!(self.assignment(def), Some((_, Rvalue::Aggregate(..))))
                                && self.consumer(def, Place::from(local)) == Some(read)
                            {
                                let mut chain = vec![def];
                                chain.extend(&path);
                                work.push((def, components, chain));
                                continue;
                            }
                        }
                    }
                    let mut recipient = dest.clone();
                    recipient.components = components;
                    for part in &recipient.components {
                        part.project(&mut recipient.id, &mut recipient.name)
                    }
                    // The element of a Vec is a logical destination.
                    // Keep its container id, not a fictitious MIR index.
                    if vector {
                        recipient.id = dest.id.clone();
                    }
                    let ty = self
                        .tcx
                        .erase_and_anonymize_regions(op.ty(self.mir, self.tcx));
                    recipient.ty = self.category(ty);
                    let string = ty.ty_adt_def().is_some_and(|d| {
                        self.tcx.is_lang_item(d.did(), rustc_hir::LangItem::String)
                    });
                    let literal = self.primitive_constant(op);
                    let input = self.describe_input(op, read, Some(i), &recipient);
                    if input.is_none() && !literal {
                        continue;
                    }
                    let mut route = input
                        .iter()
                        .flat_map(|x| x.definitions.iter().rev().copied())
                        .collect::<Vec<_>>();
                    route.extend(path.iter().copied());
                    let evidence = format!(
                        "{read:?} operand {i}: {op:?} → {:?} via {route:?}",
                        recipient.components
                    );
                    let origin = StoreOrigin::Element {
                        read,
                        operand: i,
                        vector,
                        string,
                        literal,
                        aggregate: PlaceId::new(self.tcx, *root),
                    };
                    let fact = Fact::Store {
                        dest: recipient,
                        origin: Some(origin),
                        stored: input.map(Box::new),
                        iterator: false,
                    };
                    extra.push(Proven {
                        execution:Default::default(),
                        node: p.node,
                        order: (p.order.0, p.order.1, p.order.2.saturating_add(i + 1)),
                        domain: p.domain.clone(),
                        route,
                        arm: p.arm,
                        cue: p.cue.clone(),
                        context: p.context.clone(),
                        fact,
                        evidence,
                        last_read: None,
                        contrast: None,
                        departure: p.departure,
                        approach: p.approach,
                        expansion: None,
                        capture: None,
                        both: None,
                    });
                }
            }
        }
        proofs.extend(extra)
    }
}
