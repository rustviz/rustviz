//! Prove which component receives a value. Walk forward only through
//! single-definition temporaries, stopping at the first real operand.
//! Product positions are MIR aggregate slots, including named fields.
use super::*;

impl Component {
    fn project(&self, id: &mut PlaceId, name: &mut String) {
        use crate::facts::EndProjection as E;
        let field = match self {
            Self::Array { index, length } => {
                id.projection.push(E::ConstantIndex {
                    offset: *index as u64,
                    min_length: *length as u64,
                    from_end: false,
                });
                if name.contains(' ') {
                    *name = format!("element {index} of {name}")
                } else {
                    name.push_str(&format!("[{index}]"))
                }
                return;
            }
            Self::Variant {
                variant,
                index,
                field,
                variant_name,
                arity,
            } => {
                id.projection
                    .extend([E::Downcast(*variant), E::Field(*index)]);
                *name = if *arity == 1 {
                    format!("the {variant_name} payload of {name}")
                } else {
                    format!("field {field} of the {variant_name} variant in {name}")
                };
                return;
            }
            Self::Field { index, field, .. } => {
                id.projection.push(E::Field(*index));
                field.clone()
            }
            Self::Tuple(index) => {
                id.projection.push(E::Field(*index));
                index.to_string()
            }
        };
        if name.contains(' ') {
            *name = format!("field {field} of {name}")
        } else {
            name.push('.');
            name.push_str(&field)
        }
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn component(
        &self,
        kind: &AggregateKind<'tcx>,
        i: usize,
        n: usize,
    ) -> Option<Component> {
        if i >= n {
            return None;
        }
        Some(match kind {
            AggregateKind::Array(_) => Component::Array {
                index: i,
                length: n,
            },
            AggregateKind::Tuple => Component::Tuple(i),
            AggregateKind::Adt(id, v, .., None) => {
                let adt = self.tcx.adt_def(*id);
                let variant = adt.variant(*v);
                if variant.fields.len() != n || adt.is_union() {
                    return None;
                }
                let field = variant
                    .fields
                    .get(rustc_abi::FieldIdx::from_usize(i))?
                    .name
                    .to_string();
                if adt.is_enum() {
                    Component::Variant {
                        variant: v.index(),
                        index: i,
                        field,
                        variant_name: variant.name.to_string(),
                        arity: n,
                    }
                } else {
                    Component::Field {
                        index: i,
                        field,
                        adt: variant.name.to_string(),
                    }
                }
            }
            _ => return None,
        })
    }

    pub(super) fn receiving_place(&self, p: Place<'tcx>) -> Option<Named> {
        if p.as_local() == Some(RETURN_PLACE) {
            return Some(Named {
                id: PlaceId::local(RETURN_PLACE),
                name: "the return value".into(),
                ty: self.category(p.ty(self.mir, self.tcx).ty),
                components: vec![],
            });
        }
        self.named(p)
    }

    // An aggregate can in turn be an operand of another aggregate.
    // Require the drawn endpoint to be the root or the exact component.
    pub(super) fn assembled(
        &self,
        to: &Target,
        p: Place<'tcx>,
        parts: &[Component],
        leaf: Category,
    ) -> Option<Destination> {
        if parts.is_empty() && *to == Target::Return && p.as_local() == Some(RETURN_PLACE) {
            return Some(Destination::Return);
        }
        let mut dest = self.receiving_place(p)?;
        if !parts.is_empty() && !dest.id.projection.is_empty() {
            return None;
        }
        for part in parts {
            part.project(&mut dest.id, &mut dest.name)
        }
        if !self.place_matches(to, p) && !matches!(to,Target::Place(id) if *id==dest.id) {
            return None;
        }
        dest.ty = leaf;
        dest.components = parts.to_vec();
        Some(Destination::Place(dest))
    }

    pub(super) fn deliver(
        &self,
        route: &mut Vec<Location>,
        mut temp: Place<'tcx>,
        to: &Target,
        mut parts: Vec<Component>,
        leaf: Category,
    ) -> Option<Destination> {
        for _ in 0..16 {
            if let Some(d) = self.assembled(to, temp, &parts, leaf) {
                return Some(d);
            }
            let at = self.consumer(*route.last()?, temp)?;
            if route.contains(&at) {
                return None;
            }
            route.push(at);
            if let Some(TerminatorKind::Call { func, args, .. }) = self.term(at) {
                if *to != Target::Call(at) || !parts.is_empty() {
                    return None;
                }
                let i = args.iter().position(|a| a.node.place() == Some(temp))?;
                return self.call_input(at, func, i);
            }
            let (dest, rv) = self.assignment(at)?;
            match rv {
                Rvalue::Use(op) if op.place() == Some(temp) => {}
                Rvalue::Aggregate(kind, ops) => {
                    let i = ops.iter().position(|op| op.place() == Some(temp))?;
                    if matches!(&**kind, AggregateKind::Closure(..)) {
                        if !parts.is_empty() {
                            return None;
                        }
                        return self.capture_destination(route, *dest, kind, i, to);
                    }
                    parts.insert(0, self.component(kind, i, ops.len())?);
                }
                _ => return None,
            }
            temp = *dest;
        }
        None
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A single aggregate write can initialize several distinct field
    // columns. Match the exact product projection and input position.
    // Describe the state change here, leaving direction to the arrow.
    pub(super) fn member_store(
        &self,
        p: &PlaceId,
        root: Place<'tcx>,
        rv: &Rvalue<'tcx>,
    ) -> Option<Fact> {
        let [crate::facts::EndProjection::Field(i)] = &p.projection[..] else {
            return None;
        };
        if root.as_local() != Some(p.local) {
            return None;
        }
        let Rvalue::Aggregate(kind, ops) = rv else {
            return None;
        };
        let part = self.component(kind, *i, ops.len())?;
        if !matches!(part, Component::Field { .. } | Component::Tuple(_)) {
            return None;
        }
        let input = ops.iter().nth(*i)?;
        let ty = self
            .tcx
            .erase_and_anonymize_regions(input.ty(self.mir, self.tcx));
        let Destination::Place(dest) =
            self.assembled(&Target::Place(p.clone()), root, &[part], self.category(ty))?
        else {
            return None;
        };
        if dest.id != *p {
            return None;
        }
        let string = ty
            .ty_adt_def()
            .is_some_and(|d| self.tcx.is_lang_item(d.did(), rustc_hir::LangItem::String));
        let copy = self
            .tcx
            .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty);
        let constant = copy && self.primitive_constant(input);
        let origin = Some(StoreOrigin::Member {
            operand: *i,
            string,
            copy,
            constant,
        });
        Some(Fact::Store {
            dest,
            origin,
            iterator: false,
        })
    }

    // Describe construction, never evaluate a constant. MIR can
    // contain a constant of a non-Copy type. Limit this to primitive
    // values, excluding references, pointers and all promotions.
    pub(super) fn primitive_constant(&self, op: &Operand<'tcx>) -> bool {
        matches!(op, Operand::Constant(_))
            && matches!(
                op.ty(self.mir, self.tcx).kind(),
                ty::Bool | ty::Int(_) | ty::Uint(_) | ty::Char | ty::Float(_)
            )
    }

    pub(super) fn string_origin(&self, ty: Ty<'tcx>) -> Option<StoreOrigin> {
        self.tcx
            .is_lang_item(ty.ty_adt_def()?.did(), rustc_hir::LangItem::String)
            .then_some(StoreOrigin::OwnedString)
    }

    pub(super) fn construction(&self, rv: &Rvalue<'tcx>) -> Option<StoreOrigin> {
        let Rvalue::Aggregate(kind, ops) = rv else {
            if matches!(rv,Rvalue::Use(op) if self.primitive_constant(op)) {
                return Some(StoreOrigin::Scalar);
            }
            return self.string_origin(rv.ty(self.mir, self.tcx));
        };
        if matches!(**kind, AggregateKind::Closure(..)) {
            return Some(StoreOrigin::Closure);
        }
        let arity = ops.len();
        let form = match self.component(kind, 0, arity)? {
            Component::Tuple(_) => Construction::Tuple,
            Component::Array { .. } => Construction::Array,
            Component::Field { adt, .. } => Construction::Struct(adt),
            Component::Variant {
                variant,
                variant_name,
                ..
            } => Construction::Variant {
                index: variant,
                name: variant_name,
            },
        };
        // Tuple and struct members can have their own field dots.
        // On an array or variant only use the collective claim if
        // every slot is supplied by a primitive constant operand.
        let constants = matches!(form, Construction::Array | Construction::Variant { .. })
            && ops.iter().all(|op| self.primitive_constant(op));
        Some(StoreOrigin::Aggregate {
            form,
            arity,
            constants,
        })
    }

    // Returning a value directly into a place is different from
    // transferring it out of a staging slot. Require both the actual
    // operand and the type check before calling the latter a move.
    pub(super) fn result_movement(
        &self,
        route: &[Location],
        tmp: Place<'tcx>,
    ) -> Option<ResultPath> {
        let &[call, at] = route else { return None };
        if self.consumer(call, tmp) != Some(at) {
            return None;
        }
        let (_, rv) = self.assignment(at)?;
        let (operand, op) = match rv {
            Rvalue::Use(op) if op.place() == Some(tmp) => (0, op),
            Rvalue::Aggregate(_, ops) => ops
                .iter()
                .enumerate()
                .find(|(_, op)| op.place() == Some(tmp))?,
            _ => return None,
        };
        let ty = self
            .tcx
            .erase_and_anonymize_regions(op.ty(self.mir, self.tcx));
        let copy = self
            .tcx
            .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty);
        if !matches!(
            (op, copy),
            (Operand::Copy(_), true) | (Operand::Move(_), false)
        ) {
            return None;
        }
        Some(ResultPath::Staged {
            source: PlaceId::new(self.tcx, tmp),
            operand,
            copy,
            assignment: None,
        })
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A const operand has no source place. A static read really
    // does copy from a place. Require both rustc's static reference
    // local and the same allocation at the making of that reference.
    pub(super) fn item_read(&self, at: Location, rv: &Rvalue<'tcx>) -> Option<StoreOrigin> {
        use rustc_hir::def::DefKind;
        let Rvalue::Use(op) = rv else { return None };
        let item = |id: rustc_hir::def_id::DefId| {
            let name = self.tcx.opt_item_name(id)?.to_string();
            (id.is_local() && self.tcx.def_path_str(id) == name).then_some(name)
        };
        match op {
            Operand::Constant(c) if self.primitive_constant(op) => {
                let Const::Unevaluated(u, _) = c.const_ else {
                    return None;
                };
                if u.promoted.is_some()
                    || !matches!(self.tcx.def_kind(u.def), DefKind::Const { .. })
                {
                    return None;
                }
                Some(StoreOrigin::NamedConstant { item: item(u.def)? })
            }
            Operand::Copy(p) if matches!(&p.projection[..], [ProjectionElem::Deref]) => {
                let LocalInfo::StaticRef {
                    def_id,
                    is_thread_local: false,
                } = *self.mir.local_decls[p.local].local_info()
                else {
                    return None;
                };
                let address = Location {
                    block: at.block,
                    statement_index: at.statement_index.checked_sub(1)?,
                };
                let (d, Rvalue::Use(Operand::Constant(c))) = self.assignment(address)? else {
                    return None;
                };
                if d.as_local() != Some(p.local)
                    || c.check_static_ptr(self.tcx) != Some(def_id)
                    || !self.tcx.type_is_copy_modulo_regions(
                        self.mir.typing_env(self.tcx),
                        p.ty(self.mir, self.tcx).ty,
                    )
                {
                    return None;
                }
                Some(StoreOrigin::StaticRead {
                    item: item(def_id)?,
                    source: PlaceId::new(self.tcx, *p),
                    address,
                })
            }
            _ => None,
        }
    }
}
