//! A return slot is a write, not another use of the caller's
//! parameter. Bind the write to the actual supplying read. Arithmetic
//! with overflow checks first writes a pair; only field 0 is the
//! result, and it reaches the output only on the check's normal edge.
use super::*;

pub(super) mod reference;
mod words;

struct Value {
    name: Named,
    read: Location,
    mode: Pass,
    operation: Option<&'static str>,
    steps: Vec<Location>,
}
impl<'tcx> Compiler<'_, 'tcx> {
    fn output_value(&self, op: &Operand<'tcx>, at: Location) -> Option<Value> {
        let mut p = op.place()?;
        if let Some(name) = self.named(p) {
            if self.question_slots.contains(&p.local) || self.iterators.contains(&p.local) {
                return None;
            }
            return Some(Value {
                name,
                read: at,
                mode: self.passing(op)?,
                operation: None,
                steps: vec![],
            });
        }
        let mut steps = vec![];
        let mut take = at;
        if let Some(tmp) = p.as_local() {
            let &[def] = self.definitions.get(&tmp)?.as_slice() else {
                return None;
            };
            let (lhs, Rvalue::Use(input)) = self.assignment(def)? else {
                return None;
            };
            if *lhs != p || self.consumer(def, p) != Some(at) {
                return None;
            }
            take = def;
            steps.push(def);
            p = input.place()?;
        }
        let [ProjectionElem::Field(result, _)] = &p.projection[..] else {
            return None;
        };
        if result.index() != 0
            || !p.ty(self.mir, self.tcx).ty.is_integral()
            || self.exposed.contains(&p.local)
            || self.mir.local_decls[p.local].is_user_variable()
        {
            return None;
        }
        let &[calc] = self.definitions.get(&p.local)?.as_slice() else {
            return None;
        };
        let (pair, Rvalue::BinaryOp(op, args)) = self.assignment(calc)? else {
            return None;
        };
        if pair.as_local() != Some(p.local) {
            return None;
        }
        let operation = match op {
            BinOp::AddWithOverflow => "sum",
            BinOp::SubWithOverflow => "difference",
            BinOp::MulWithOverflow => "product",
            _ => return None,
        };
        let check = calc.successor_within_block();
        let TerminatorKind::Assert {
            cond,
            expected: false,
            target,
            ..
        } = self.term(check)?
        else {
            return None;
        };
        let flag = cond.place()?;
        if flag.local != p.local
            || !matches!(&flag.projection[..],[ProjectionElem::Field(f,_)] if f.index()==1)
            || target.start_location() != take
            || self.prev.get(&take)?.as_slice() != [check]
        {
            return None;
        }
        steps.push(calc);
        let Operand::Copy(tmp) = args.0 else {
            return None;
        };
        let &[read] = self.definitions.get(&tmp.as_local()?)?.as_slice() else {
            return None;
        };
        let (lhs, Rvalue::Use(Operand::Copy(src))) = self.assignment(read)? else {
            return None;
        };
        if *lhs != tmp
            || self.consumer(read, tmp) != Some(calc)
            || self.question_slots.contains(&src.local)
        {
            return None;
        }
        Some(Value {
            name: self.named(*src)?,
            read,
            mode: Pass::Copy,
            operation: Some(operation),
            steps,
        })
    }

    // The operand used as an anchor can be the right input
    // (e.g. f() + n). Bind the *calculation*, the copied operand,
    // and every field from the successful checked pair to the return
    // slot. This also works when there was no dot for that copy.
    pub(super) fn calculated(&self, g: &Demand) -> Option<(Delivery, Vec<Location>)> {
        if g.source_side
            || g.receipt
            || g.argument.is_some()
            || g.selection.is_some()
            || g.read != g.at
            || g.carried.is_some()
        {
            return None;
        }
        let (out, rv) = self.assignment(g.at)?;
        if out.as_local() != Some(RETURN_PLACE) || !self.returns_intact(g.at) {
            return None;
        }
        let (op, components) = match (rv, g.operand) {
            (Rvalue::Use(op), None) => (op, vec![]),
            (Rvalue::Aggregate(k, ops), Some(i)) => {
                (ops.iter().nth(i)?, vec![self.component(k, i, ops.len())?])
            }
            _ => return None,
        };
        let mut defs = vec![];
        let mut p = op.place()?;
        let mut take = g.at;
        if p.as_local().is_some() {
            let def = self.prior(p, g.at)?;
            let (slot, Rvalue::Use(next)) = self.assignment(def)? else {
                return None;
            };
            if *slot != p || self.consumer(def, p) != Some(g.at) {
                return None;
            }
            take = def;
            defs.push(def);
            p = next.place()?;
        }
        if !matches!(&p.projection[..],[ProjectionElem::Field(f,_)] if f.index()==0)
            || !p.ty(self.mir, self.tcx).ty.is_integral()
        {
            return None;
        }
        let calc = self.prior(p, take)?;
        let (slot, Rvalue::BinaryOp(kind, args)) = self.assignment(calc)? else {
            return None;
        };
        if slot.as_local() != Some(p.local) {
            return None;
        }
        let operation = match kind {
            BinOp::AddWithOverflow => "sum",
            BinOp::SubWithOverflow => "difference",
            BinOp::MulWithOverflow => "product",
            _ => return None,
        };
        let check = calc.successor_within_block();
        let TerminatorKind::Assert {
            cond,
            expected: false,
            target,
            ..
        } = self.term(check)?
        else {
            return None;
        };
        let flag = cond.place()?;
        if flag.local != p.local
            || !matches!(&flag.projection[..],[ProjectionElem::Field(f,_)] if f.index()==1)
            || target.start_location() != take
            || self.prev.get(&take)?.as_slice() != [check]
        {
            return None;
        }
        let (input_slot, place, read) =
            [&args.0, &args.1]
                .into_iter()
                .enumerate()
                .find_map(|(i, arg)| {
                    let Operand::Copy(input) = arg else {
                        return None;
                    };
                    if let Some(name) = self.named(*input) {
                        return Some((i, name, calc));
                    }
                    let def = self.prior(*input, calc)?;
                    let (dest, Rvalue::Use(Operand::Copy(q))) = self.assignment(def)? else {
                        return None;
                    };
                    if input != dest
                        || self.consumer(def, *input) != Some(calc)
                        || self.question_slots.contains(&q.local)
                    {
                        return None;
                    }
                    Some((i, self.named(*q)?, def))
                })?;
        defs.push(calc);
        let mut route = vec![read];
        if read != calc {
            route.push(calc)
        }
        route.push(check);
        if take != g.at {
            route.push(take)
        }
        route.push(g.at);
        let mut dest = self.receiving_place(*out)?;
        let root = dest.id.clone();
        for part in &components {
            part.project(&mut dest.id, &mut dest.name)
        }
        dest.components = components.clone();
        dest.ty = self.category(op.ty(self.mir, self.tcx));
        let input = Some(place.id.clone());
        let origin = ItemOrigin::Binding {
            place,
            mode: Pass::Copy,
        };
        let parcel = Parcel::Calculation {
            operation,
            input_slot,
            result: PlaceId::new(self.tcx, p),
        };
        Some((
            Delivery {
                or_pattern: None,
                reborrow: None,
                binding_read: None,
                same_arm: false,
                selector: None,
                parcel: Some(parcel),
                origin,
                selection: vec![],
                definitions: defs,
                extracted: false,
                mode: Pass::Copy,
                destination: Recipient::Binding { root, dest },
                read: g.read,
                source_side: false,
                receipt: false,
                components,
                input,
                operand: g.operand,
            },
            route,
        ))
    }

    pub(super) fn outputs(&self, out: &mut Vec<Proven>, nodes: &[roxmltree::Node<'_, '_>]) {
        let mut anchors = BTreeMap::new();
        for p in out.iter() {
            let Some(&n) = nodes.get(p.node) else {continue};
            if p.capture.is_some() || n.attribute("data-rv-kind") != Some("dot") {
                continue;
            }
            let Some(l) = n
                .attribute("data-rv-v2-local")
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            let read = match p.domain.witness {
                MarkWitness::Point(Cut::At(a) | Cut::AfterNormal(a)) | MarkWitness::Edge(a, _) => a,
                _ => continue,
            };
            if !matches!(
                p.fact,
                Fact::Copy { .. }
                    | Fact::Move { .. }
                    | Fact::LastUse { .. }
                    | Fact::CallerBoundary { .. }
                    | Fact::FieldsMoved { .. }
            ) {
                continue;
            }
            anchors.entry((read, Local::from_u32(l))).or_insert((
                p.node,
                p.domain.clone(),
                p.order,
            ));
        }
        for &at in self.definitions.get(&RETURN_PLACE).into_iter().flatten() {
            let Some((root, rv)) = self.assignment(at) else {
                continue;
            };
            if root.as_local() != Some(RETURN_PLACE) || !self.returns_intact(at) {
                continue;
            }
            let build =
                |op: &Operand<'tcx>, slot: Option<usize>, parts: &[Component]| -> Option<Proven> {
                    let v = self.output_value(op, at)?;
                    // Direct whole-binding returns have a single read
                    // obligation. Avoid repeating the transfer arrow.
                    if v.operation.is_none() && v.name.id.projection.is_empty() {
                        return None;
                    }
                    let (node, domain, order) = anchors.get(&(v.read, v.name.id.local))?;
                    let mut d = domain.clone();
                    d.witness = MarkWitness::Point(Cut::At(at));
                    let dest = if parts.is_empty() {
                        self.receiving_place(*root)?
                    } else {
                        let Destination::Place(dest) = self.assembled(
                            &Target::Return,
                            *root,
                            parts,
                            self.category(op.ty(self.mir, self.tcx)),
                        )?
                        else {
                            return None;
                        };
                        dest
                    };
                    let arm = self.branch(at);
                    if self.branch(v.read) != arm {
                        return None;
                    }
                    let cue = arm.and_then(|(x, y)| self.cue(x, y));
                    let mut route: Vec<_> = v.steps.iter().rev().copied().collect();
                    if v.read != at {
                        route.insert(0, v.read);
                    }
                    route.push(at);
                    let evidence = route
                        .iter()
                        .map(|&x| format!("{x:?} {}", self.raw.mir.steps[&loc(x)].stmt))
                        .collect::<Vec<_>>()
                        .join(" → ");
                    let fact = Fact::Output {
                        source: v.name,
                        dest,
                        mode: v.mode,
                        operation: v.operation,
                        slot,
                        steps: v.steps,
                    };
                    Some(Proven {
                        execution:Default::default(),
                        node: *node,
                        domain: d,
                        fact,
                        order: (order.0, order.1 + 1, slot.unwrap_or_default()),
                        context: vec![Cut::At(v.read), Cut::At(at)],
                        route,
                        evidence,
                        arm,
                        cue,
                        departure: None,
                        expansion: None,
                        capture: None,
                        contrast: None,
                        approach: None,
                        both: None,
                        last_read: None,
                    })
                };
            match rv {
                Rvalue::Use(op) => out.extend(build(op, None, &[])),
                Rvalue::Aggregate(kind, ops) => {
                    for (i, op) in ops.iter().enumerate() {
                        if let Some(part) = self.component(kind, i, ops.len()) {
                            out.extend(build(op, Some(i), &[part]));
                        }
                    }
                }
                _ => (),
            }
        }
    }
}

// A static address is a compiler allocation. Its numeric AllocId
// changes across runs, so carry the checked DefId and the pointer's
// reaching definition. Each displayed index has its own const proof.
impl<'tcx> Compiler<'_, 'tcx> {
    fn static_target(
        &self,
        p: Place<'tcx>,
        at: Location,
        name: &str,
        via: &mut Vec<Location>,
    ) -> Option<Named> {
        let mut text = name.to_string();
        for (base, elem) in p.iter_projections().skip(1) {
            match elem {
                ProjectionElem::Deref if base.ty(self.mir,self.tcx).ty.is_ref() => {
                    text=format!("*{text}");
                }
                ProjectionElem::Index(i) => {
                    let def = self.prior(Place::from(i), at)?;
                    let (_, Rvalue::Use(Operand::Constant(c))) = self.assignment(def)? else {
                        return None;
                    };
                    let ty::Array(_, len) = *base.ty(self.mir, self.tcx).ty.kind() else {
                        return None;
                    };
                    let n = c
                        .const_
                        .try_eval_target_usize(self.tcx, self.mir.typing_env(self.tcx))?;
                    if n >= len.try_to_target_usize(self.tcx)? {
                        return None;
                    }
                    via.push(def);
                    text.push_str(&format!("[{n}]"));
                }
                ProjectionElem::Field(f, _) => {
                    let ty = base.ty(self.mir, self.tcx).ty;
                    let field = match ty.kind() {
                        ty::Tuple(..) => f.index().to_string(),
                        ty::Adt(d, _) if d.is_struct() => {
                            d.non_enum_variant().fields.get(f)?.name.to_string()
                        }
                        _ => return None,
                    };
                    text.push_str(&format!(".{field}"));
                }
                _ => return None,
            }
        }
        self.name_projection(p, p.projection.len(), text)
    }

    pub(super) fn static_output(&self, g: &Demand) -> Option<(Delivery, Vec<Location>)> {
        if g.read != g.at
            || g.receipt
            || g.selection.is_some()
            || g.carried.is_some()
            || g.argument.is_some()
            || !self.reachable.contains(&g.read)
        {
            return None;
        }
        let (out, rv) = self.assignment(g.at)?;
        let returning = out.as_local() == Some(RETURN_PLACE);
        let mut forwarded = false;
        let mut components = vec![];
        let mut slice = false;
        let (mut p, mut kind, mut issue, operand) = match rv {
            Rvalue::Use(op @ Operand::Copy(p)) if self.passing(op) == Some(Pass::Copy) => {
                (*p, None, None, g.source_side.then_some(0))
            }
            Rvalue::Use(o) if !g.source_side && o.ty(self.mir, self.tcx).is_ref() => {
                forwarded = true;
                (o.place()?, None, None, None)
            }
            Rvalue::Ref(r, k, p)
                if returning && !g.source_side && matches!(r.kind(), ty::ReVar(_)) =>
            {
                let kind = match k {
                    BorrowKind::Shared => LoanKind::Shared,
                    BorrowKind::Mut {
                        kind: MutBorrowKind::Default,
                    } => LoanKind::Mutable,
                    _ => return None,
                };
                (*p, Some(kind), Some(g.read), None)
            }
            Rvalue::Aggregate(k, ops) if returning && !g.source_side => {
                let i = g.operand?;
                let arg = ops.iter().nth(i)?;
                if !arg.ty(self.mir, self.tcx).is_ref() {
                    return None;
                }
                components.push(self.component(k, i, ops.len())?);
                (arg.place()?, None, None, Some(i))
            }
            Rvalue::Cast(
                CastKind::PointerCoercion(ty::adjustment::PointerCoercion::Unsize, _),
                op,
                t,
            ) if returning && !g.source_side => {
                if !matches!((op.ty(self.mir,self.tcx).kind(),t.kind()),(ty::Ref(_,a,m),ty::Ref(_,b,n))
                    if !m.is_mut() && !n.is_mut() && matches!((a.kind(),b.kind()),
                        (ty::Array(x,_),ty::Slice(y)) if x==y))
                {
                    return None;
                }
                slice = true;
                (op.place()?, None, None, None)
            }
            _ => return None,
        };
        let input = Some(PlaceId::new(self.tcx, p));
        let mut links = vec![];
        let mut cursor = g.at;
        let mut address = None;
        for _ in 0..16 {
            let def = self.prior(Place::from(p.local), cursor)?;
            if links.contains(&def) {
                return None;
            }
            let (slot, r) = self.assignment(def)?;
            if slot.as_local() != Some(p.local) {
                return None;
            }
            match r {
                Rvalue::Ref(r, k, q) if matches!(r.kind(), ty::ReVar(_)) && !g.source_side => {
                    if p.projection[..] != [ProjectionElem::Deref]
                        && !(cursor == g.read
                            && p.as_local().is_some()
                            && (slice || operand.is_some() || forwarded))
                    {
                        return None;
                    }
                    let parent = match k {
                        BorrowKind::Shared => LoanKind::Shared,
                        BorrowKind::Mut {
                            kind: MutBorrowKind::Default,
                        } => LoanKind::Mutable,
                        _ => return None,
                    };
                    if kind.is_some_and(|v| v != parent) {
                        return None;
                    }
                    kind = Some(parent);
                    issue.get_or_insert(def);
                    links.push(def);
                    p = *q;
                    cursor = def;
                }
                Rvalue::Use(Operand::Constant(c))
                    if p.projection.first() == Some(&ProjectionElem::Deref) =>
                {
                    let LocalInfo::StaticRef {
                        def_id,
                        is_thread_local: false,
                    } = *self.mir.local_decls[p.local].local_info()
                    else {
                        return None;
                    };
                    if c.check_static_ptr(self.tcx) != Some(def_id) || !def_id.is_local() {
                        return None;
                    }
                    address = Some((def, self.tcx.def_path_str(def_id)));
                    break;
                }
                _ => return None,
            }
        }
        let (pointer, item) = address?;
        let mut route = vec![pointer];
        let place = self.static_target(p, cursor, &item, &mut route)?;
        let (origin, mode) = if let (Some(kind), Some(issue)) = (kind, issue) {
            (
                ItemOrigin::Borrow {
                    source: place,
                    kind,
                    producer: None,
                    issue,
                },
                Pass::ByValue,
            )
        } else {
            if !matches!(rv, Rvalue::Use(Operand::Copy(_))) {
                return None;
            }
            (
                ItemOrigin::Binding {
                    place,
                    mode: Pass::Copy,
                },
                Pass::Copy,
            )
        };
        route.extend(links.iter().rev().copied());
        route.push(g.at);
        let mut dest = self.receiving_place(*out)?;
        let root = dest.id.clone();
        for part in &components {
            part.project(&mut dest.id, &mut dest.name)
        }
        dest.components = components.clone();
        let definitions = if slice || forwarded || !components.is_empty() {
            links
        } else {
            vec![]
        };
        let parcel = Parcel::Static {
            item,
            address: PlaceId::local(p.local),
            slice,
        };
        Some((
            Delivery {
                or_pattern: None,
                origin,
                destination: Recipient::Binding { root, dest },
                parcel: Some(parcel),
                mode,
                definitions,
                source_side: g.source_side,
                extracted: false,
                receipt: false,
                input,
                read: g.read,
                operand,
                components,
                binding_read: None,
                same_arm: false,
                reborrow: None,
                selection: vec![],
                selector: None,
            },
            route,
        ))
    }
}
