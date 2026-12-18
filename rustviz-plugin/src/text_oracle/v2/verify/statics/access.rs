//! A static has a declaration and separate uses in other MIR bodies.
//! Its address local, allocation and declaration must denote one item.
use super::*;

struct Access {
    fact: Fact,
    route: Vec<Location>,
    line: usize,
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn static_access(
        &self,
        at: Location,
        slot: Option<usize>,
        extra: &marks::Extra<'_>,
    ) -> Option<Access> {
        if self.mir[at.block].is_cleanup || !self.reachable.contains(&at) {
            return None;
        }
        let span = self.mir.source_info(at).span;
        if span.from_expansion() || span.is_dummy() {
            return None;
        }
        let line = extra.rows.get(&self.tcx.row_of(span).0)?.0;
        let mut route = vec![at];
        let (p, action) = if let Some(argument) = slot {
            let TerminatorKind::Call {
                args,
                func,
                fn_span,
                ..
            } = self.term(at)?
            else {
                return None;
            };
            if fn_span.from_expansion() {
                return None;
            }
            let mut receiver = args.get(argument.checked_sub(1)?)?.node.place()?;
            let callee = self.callee(at, func)?;
            let mut kind = None;
            loop {
                let l = receiver.as_local()?;
                if l.index() <= self.mir.arg_count
                    || self.names.contains_key(&l)
                    || self.mir.local_decls[l].is_user_variable()
                {
                    return None;
                }
                let &[prev] = self.definitions.get(&l)?.as_slice() else {
                    return None;
                };
                if route.contains(&prev) || self.prior(receiver, *route.last()?) != Some(prev) {
                    return None;
                }
                let (dest, rv) = self.assignment(prev)?;
                if *dest != receiver || self.mir.source_info(prev).span.from_expansion() {
                    return None;
                }
                route.push(prev);
                receiver = match rv {
                    Rvalue::Cast(
                        CastKind::PointerCoercion(ty::adjustment::PointerCoercion::Unsize, _),
                        op,
                        target,
                    ) if target.is_ref() && op.ty(&self.mir.local_decls, self.tcx).is_ref() => {
                        op.place()?
                    }
                    Rvalue::Ref(_, borrow, source)
                        if source.projection.first() == Some(&ProjectionElem::Deref) =>
                    {
                        let mutable = match borrow {
                            BorrowKind::Shared => false,
                            BorrowKind::Mut {
                                kind: MutBorrowKind::Default | MutBorrowKind::TwoPhaseBorrow,
                            } => true,
                            _ => return None,
                        };
                        if kind.replace(mutable).is_some_and(|m| m != mutable) {
                            return None;
                        }
                        if matches!(
                            self.mir.local_decls[source.local].local_info(),
                            LocalInfo::StaticRef { .. }
                        ) {
                            break (
                                *source,
                                StaticAction::Lend {
                                    callee,
                                    argument,
                                    mutable,
                                },
                            );
                        }
                        if source.projection[..] != [ProjectionElem::Deref] {
                            return None;
                        }
                        Place::from(source.local)
                    }
                    _ => return None,
                };
            }
        } else {
            let (dest, rv) = self.assignment(at)?;
            if matches!(
                self.mir.local_decls[dest.local].local_info(),
                LocalInfo::StaticRef { .. }
            ) && !dest.projection.is_empty()
            {
                let moved = match rv {
                    Rvalue::Use(Operand::Move(p))
                        if !self.tcx.type_is_copy_modulo_regions(
                            self.mir.typing_env(self.tcx),
                            self.tcx
                                .erase_and_anonymize_regions(p.ty(self.mir, self.tcx).ty),
                        ) =>
                    {
                        self.named(*p).or_else(|| {
                            let prev = self.prior(*p, at)?;
                            if self.consumer(prev, *p) != Some(at) {
                                return None;
                            }
                            let (result, Rvalue::Use(Operand::Move(source))) =
                                self.assignment(prev)?
                            else {
                                return None;
                            };
                            if result != p {
                                return None;
                            }
                            let name = self.named(*source)?;
                            route.push(prev);
                            Some(name)
                        })
                    }
                    _ => None,
                };
                let replaced = (|| {
                    let &[drop] = self.prev.get(&at)?.as_slice() else {
                        return None;
                    };
                    let TerminatorKind::Drop {
                        place,
                        replace: true,
                        target,
                        ..
                    } = self.term(drop)?
                    else {
                        return None;
                    };
                    if place != dest
                        || target.start_location() != at
                        || !self.real_edge(drop, at)
                        || !place
                            .ty(self.mir, self.tcx)
                            .ty
                            .needs_drop(self.tcx, self.mir.typing_env(self.tcx))
                    {
                        return None;
                    }
                    let block =
                        runtime::Replay::new(self)?.replaced_referent(self, drop, *place)?;
                    route.push(drop);
                    Some((format!("{drop:?}"), block))
                })();
                // Two writes can occupy one note. Establish their order
                // only inside an uninterrupted sequence of MIR statements.
                let another = dest.projection[..] == [ProjectionElem::Deref]
                    && (0..at.statement_index).any(|statement_index| {
                        let before = Location {
                            block: at.block,
                            statement_index,
                        };
                        let Some((prior, _)) = self.assignment(before) else {
                            return false;
                        };
                        let info = |l: Local| match self.mir.local_decls[l].local_info() {
                            LocalInfo::StaticRef {
                                def_id,
                                is_thread_local: false,
                            } => Some(*def_id),
                            _ => None,
                        };
                        prior.projection[..] == [ProjectionElem::Deref]
                            && info(prior.local).is_some()
                            && info(prior.local) == info(dest.local)
                            && !self.mir.source_info(before).span.from_expansion()
                            && self.tcx.row_of(self.mir.source_info(before).span)
                                == self.tcx.row_of(span)
                    });
                (
                    *dest,
                    StaticAction::Write {
                        moved,
                        replaced,
                        another,
                    },
                )
            } else if let Rvalue::Use(Operand::Copy(source)) = rv {
                if self.names.contains_key(&dest.local) {
                    return None;
                }
                (*source, StaticAction::Copy)
            } else if let Rvalue::BinaryOp(_, ops) = rv {
                let Operand::Copy(left) = ops.0 else {
                    return None;
                };
                (left, StaticAction::Copy)
            } else {
                return None;
            }
        };
        if p.projection.first() != Some(&ProjectionElem::Deref)
            || p.projection[1..].iter().enumerate().any(|(i, e)| match e {
                ProjectionElem::Field(..)
                | ProjectionElem::Index(_)
                | ProjectionElem::ConstantIndex { .. } => false,
                ProjectionElem::Deref => {
                    i + 2 != p.projection.len()
                        || !matches!(action, StaticAction::Lend { mutable: false, .. })
                }
                _ => true,
            })
        {
            return None;
        }
        let LocalInfo::StaticRef {
            def_id,
            is_thread_local: false,
        } = *self.mir.local_decls[p.local].local_info()
        else {
            return None;
        };
        let id = def_id.as_local()?;
        crate::facts::declared_static(self.tcx, id)?;
        if matches!(
            action,
            StaticAction::Write { .. } | StaticAction::Lend { mutable: true, .. }
        ) && !self.tcx.is_mutable_static(def_id)
        {
            return None;
        }
        let &[address] = self.definitions.get(&p.local)?.as_slice() else {
            return None;
        };
        let (result, Rvalue::Use(Operand::Constant(c))) = self.assignment(address)? else {
            return None;
        };
        if result.as_local() != Some(p.local)
            || c.check_static_ptr(self.tcx) != Some(def_id)
            || !address.dominates(at, self.mir.basic_blocks.dominators())
        {
            return None;
        }
        route.push(address);
        route.reverse();
        let root = self.tcx.def_path_str(def_id);
        let name = if p.projection.len() == 1 {
            format!("the static {root}")
        } else if matches!(p.projection.last(), Some(ProjectionElem::Deref)) {
            let parent = Place {
                local: p.local,
                projection: self
                    .tcx
                    .mk_place_elems(&p.projection[..p.projection.len() - 1]),
            };
            if !parent.ty(self.mir, self.tcx).ty.is_ref() {
                return None;
            }
            format!(
                "the value behind {}",
                self.name_projection(parent, 1, root)?.name
            )
        } else {
            self.name_projection(p, 1, root)?.name
        };
        let fact = Fact::StaticAccess {
            item: def_id.index.as_u32(),
            name,
            place: PlaceId::new(self.tcx, p),
            action,
        };
        Some(Access { fact, route, line })
    }

    pub(in super::super) fn static_accesses(
        &self,
        w: &Unplaced,
        extra: &marks::Extra<'_>,
        nodes: &[roxmltree::Node<'_, '_>],
        out: &mut Vec<Proven>,
    ) {
        if !self
            .mir
            .local_decls
            .iter()
            .any(|d| matches!(d.local_info(), LocalInfo::StaticRef { .. }))
        {
            return;
        }
        let body = w.base.body.def_index();
        let mut results = BTreeMap::new();
        for p in out.iter() {
            if let (Fact::Result { .. } | Fact::Relay { .. }, MarkWitness::Edge(at, _)) =
                (p.fact(), &p.domain.witness)
            {
                if let Some(node) = nodes.get(p.node) {
                    if let Some(line) = node
                        .attribute("data-rv-line")
                        .and_then(|s| s.parse::<usize>().ok())
                    {
                        results.entry((*at, line)).or_insert(p.node);
                    }
                }
            }
        }
        for &at in &self.reachable {
            let n = match self.term(at) {
                Some(TerminatorKind::Call { args, .. }) => args.len(),
                _ => 0,
            };
            for pos in 0..=n {
                let Some(access) = self.static_access(at, (pos > 0).then_some(pos), extra) else {
                    continue;
                };
                let Fact::StaticAccess { item, .. } = &access.fact else {
                    continue;
                };
                let Some(&node) = extra
                    .static_notes
                    .get(&(body, *item, access.line))
                    .or_else(|| results.get(&(at, access.line)))
                else {
                    continue;
                };
                let mut domain = w.base.clone();
                domain.mark = MarkRef::Operand(at);
                domain.witness = MarkWitness::Point(Cut::At(at));
                let arm = self.branch(at);
                out.push(Proven {
                    evidence: format!("static {item} at {at:?}, operand {pos}: {:?}", access.route),
                    node,
                    domain,
                    fact: access.fact,
                    execution: Default::default(),
                    context: vec![Cut::At(at)],
                    route: access.route,
                    order: (at.block.index(), at.statement_index, pos),
                    arm,
                    cue: arm.and_then(|(x, y)| self.cue(x, y)),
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

    // After binding the consuming mark, recheck the relationship.
    // Another call on the same displayed row is not a witness.
    pub(in super::super) fn bind_static_results(
        &self,
        proofs: &mut Vec<Proven>,
        extra: &marks::Extra<'_>,
    ) {
        if !proofs
            .iter()
            .any(|p| matches!(p.fact(), Fact::StaticAccess { .. }))
        {
            return;
        }
        let calls: BTreeSet<_> = proofs
            .iter()
            .filter_map(|p| {
                let MarkWitness::Edge(at, normal) = p.domain.witness else {
                    return None;
                };
                if !matches!(p.fact(), Fact::Result { .. } | Fact::Relay { .. })
                    || !self.real_edge(at, normal)
                {
                    return None;
                }
                Some((p.domain.body.def_index(), p.node, at))
            })
            .collect();
        proofs.retain(|p| {
            let Fact::StaticAccess { item, .. } = p.fact() else {
                return true;
            };
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                return false;
            };
            let body = p.domain.body.def_index();
            calls.contains(&(body, p.node, at))
                || extra
                    .static_notes
                    .iter()
                    .any(|(&(b, i, _), &n)| b == body && i == *item && n == p.node)
        });
    }

    pub(in super::super) fn check_static_access(
        &self,
        p: &Proven,
        at: Location,
        extra: &marks::Extra<'_>,
        nodes: &[roxmltree::Node<'_, '_>],
    ) -> bool {
        let Fact::StaticAccess {
            item,
            place,
            action,
            ..
        } = p.fact()
        else {
            return false;
        };
        let arg = match action {
            StaticAction::Lend { argument, .. } => Some(*argument),
            _ => None,
        };
        let Some(expected) = self.static_access(at, arg, extra) else {
            return false;
        };
        let Some(node) = nodes.get(p.node) else {
            return false;
        };
        let Some(&address) = p.route.first() else {
            return false;
        };
        let Some((slot, Rvalue::Use(Operand::Constant(raw)))) = self.assignment(address) else {
            return false;
        };
        let Some(def) = raw.check_static_ptr(self.tcx) else {
            return false;
        };
        let body = self.mir.source.def_id().index.as_u32();
        if !def.is_local()
            || def.index.as_u32() != *item
            || slot.as_local() != Some(place.local)
            || expected.fact != p.fact
            || expected.route != p.route
            || p.context != [Cut::At(at)]
            || p.domain.witness != MarkWitness::Point(Cut::At(at))
            || p.domain.mark != MarkRef::Operand(at)
            || p.arm != self.branch(at)
            || node
                .attribute("data-rv-line")
                .and_then(|s| s.parse::<usize>().ok())
                != Some(expected.line)
            || p.domain.body.def_index() != body
        {
            return false;
        }
        if let Some(&idx) = extra.static_notes.get(&(body, *item, expected.line)) {
            return p.node == idx
                && node.attribute("data-rv-kind") == Some("note")
                && node.attribute("data-rv-var") == Some(self.tcx.item_name(def).as_str())
                && node.text() == node.attribute("data-rv-var");
        }
        // Otherwise require the result mark of this exact consuming call.
        arg.is_some() && matches!(node.attribute("data-rv-kind"), Some("arrow" | "fn"))
    }
}
