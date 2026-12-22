//! A direct conversion can also feed a constructor. Only annotate
//! an existing receipt. Use deliver's verified component sequence,
//! including the tuple *inside* a one-field variant.
use super::*;
use rustc_hir::{ExprKind, UnOp};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) struct Member {
    #[serde(serialize_with = "locations")]
    route: Vec<Location>,
    raw: PlaceId,
    pub destination: Named,
    pub written: String,
    pub pointer: String,
    pub kind: MemberSource,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) enum MemberSource {
    Through(Named),
    Raw(Named),
    Borrow {
        source: Named,
        loan: usize,
        #[serde(serialize_with = "location")]
        issue: Location,
    },
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn member_source(&self, at: Location, slot: Place<'tcx>) -> Option<(MemberSource, String)> {
        let (lhs, Rvalue::RawPtr(by, src)) = self.assignment(at)? else {
            return None;
        };
        if *lhs != slot || src.projection.as_slice() != [ProjectionElem::Deref] {
            return None;
        }
        let ty::RawPtr(pointee, m) = *slot.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        let reference = self.mir.local_decls[src.local].ty;
        let ty::Ref(_, inner, access) = *reference.kind() else {
            return None;
        };
        let expr = self.written_pointer(at)?;
        let text = self.pointer_spelling(expr.span)?;
        let tabs = self.tcx.typeck(expr.hir_id.owner.def_id);
        let erase = |t| self.tcx.erase_and_anonymize_regions(t);
        if erase(tabs.expr_ty_adjusted_opt(expr)?) != erase(slot.ty(self.mir, self.tcx).ty)
            || erase(inner) != erase(pointee)
            || (m.is_mut() && !access.is_mut())
            || !matches!(
                (by, m),
                (RawPtrKind::Const, Mutability::Not) | (RawPtrKind::Mut, Mutability::Mut)
            )
        {
            return None;
        }
        let kind = match expr.kind {
            ExprKind::Path(..) => {
                let source = self.named(Place::from(src.local))?;
                if erase(tabs.expr_ty_opt(expr)?) != erase(reference) || text != source.name {
                    return None;
                }
                MemberSource::Through(source)
            }
            ExprKind::AddrOf(rustc_hir::BorrowKind::Raw, written, x) if written == m => {
                let source = self.named(Place::from(src.local))?;
                let ExprKind::Unary(UnOp::Deref, operand) = x.kind else {
                    return None;
                };
                if self.pointer_spelling(operand.span)? != source.name
                    || erase(tabs.expr_ty_opt(operand)?) != erase(reference)
                {
                    return None;
                }
                MemberSource::Raw(source)
            }
            ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, ..) => {
                let Formation::ThroughReference {
                    source,
                    loan,
                    issue,
                    ..
                } = self.reference_pointer(at, slot, *src, m.is_mut(), None)?
                else {
                    return None;
                };
                MemberSource::Borrow {
                    source,
                    loan,
                    issue,
                }
            }
            _ => return None,
        };
        Some((kind, text))
    }

    fn member_operand(
        &self,
        slot: Place<'tcx>,
        to: &Named,
        store: Location,
        md: &MoveData<'tcx>,
    ) -> Option<Member> {
        let l = slot.as_local()?;
        let &[address] = self.definitions.get(&l)?.as_slice() else {
            return None;
        };
        let pointer = self.raw_type(l)?;
        let (kind, written) = self.member_source(address, slot)?;
        let mut route = vec![address];
        let Destination::Place(destination) = self.deliver(
            &mut route,
            slot,
            &Target::Place(to.id.clone()),
            vec![],
            Category::Value,
        )?
        else {
            return None;
        };
        if route.last() != Some(&store)
            || route.len() != destination.components.len() + 1
            || !self
                .mir
                .source_info(store)
                .span
                .contains(self.mir.source_info(address).span)
            || !matches!(
                destination.components.as_slice(),
                [Component::Variant { arity: 1, .. }]
                    | [Component::Variant { arity: 1, .. }, Component::Tuple(_)]
                    | [Component::Field { .. }]
                    | [Component::Tuple(_)]
            )
        {
            return None;
        }
        let mut value = slot;
        for (&at, part) in route[1..].iter().zip(destination.components.iter().rev()) {
            let (root, Rvalue::Aggregate(ctor, inputs)) = self.assignment(at)? else {
                return None;
            };
            let i = inputs
                .iter()
                .position(|op| matches!(op,Operand::Move(q) if *q==value))?;
            if self.component(ctor, i, inputs.len())?.ne(part)
                || md.loc_map[at]
                    .iter()
                    .filter(|&&j| md.move_paths[md.moves[j].path].place == value)
                    .count()
                    != 1
                || self.mir.source_info(at).span.from_expansion()
            {
                return None;
            }
            value = *root;
        }
        Some(Member {
            route,
            raw: PlaceId::local(l),
            destination,
            written,
            pointer,
            kind,
        })
    }

    pub(super) fn pointer_members(&self, p: &Proven, md: &MoveData<'tcx>) -> Option<Vec<Member>> {
        let Fact::Store {
            dest,
            origin: Some(origin),
            stored: None,
            iterator: false,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(store)) = p.domain.witness else {
            return None;
        };
        let (root, Rvalue::Aggregate(_, inputs)) = self.assignment(store)? else {
            return None;
        };
        let one = match origin {
            StoreOrigin::Member {
                operand,
                copy_type: true,
                ..
            } => Some(*operand),
            StoreOrigin::Aggregate {
                form: Construction::Variant { .. },
                arity: 1,
                constants: false,
                expanded: None,
                ..
            } if dest.id == PlaceId::new(self.tcx, *root) && inputs.len() == 1 => None,
            _ => return None,
        };
        let mut members = vec![];
        for (index, op) in inputs.iter().enumerate() {
            if one.is_some_and(|i| i != index) {
                continue;
            }
            let Operand::Move(v) = op else { continue };
            match v.ty(self.mir, self.tcx).ty.kind() {
                ty::RawPtr(..) => members.push(self.member_operand(*v, dest, store, md)?),
                ty::Tuple(fields) if one.is_none() && fields.iter().any(|t| t.is_raw_ptr()) => {
                    let &[at] = self.definitions.get(&v.as_local()?)?.as_slice() else {
                        return None;
                    };
                    let (temp, Rvalue::Aggregate(kind, parts)) = self.assignment(at)? else {
                        return None;
                    };
                    if temp != v || !matches!(**kind, AggregateKind::Tuple) {
                        return None;
                    }
                    for part in parts.iter() {
                        if let Operand::Move(slot) = part {
                            if slot.ty(self.mir, self.tcx).ty.is_raw_ptr() {
                                members.push(self.member_operand(*slot, dest, store, md)?);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        (!members.is_empty()).then_some(members)
    }
}
