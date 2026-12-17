//! Precise limits on a guard borrow or pattern reborrow. The guard's
//! destructor can follow the end of the borrow of the guard itself.
use super::*;
use rustc_borrowck::consumers::{calculate_borrows_out_of_scope_at_location, BorrowIndex};

#[derive(Debug, Serialize)]
pub(in super::super) enum Limit {
    Payload {
        root: Named,
        variant: String,
        mac: String,
        #[serde(serialize_with = "location")]
        borrow: Location,
    },
    Guard {
        guard: GuardProof,
        #[serde(serialize_with = "location")]
        deref: Location,
        #[serde(serialize_with = "locations")]
        through: Vec<Location>,
        call: Option<String>,
    },
}

#[derive(Debug, Serialize)]
pub(in super::super) struct Interval {
    #[serde(serialize_with = "location")]
    pub issue: Location,
    pub loan: Loan,
    #[serde(serialize_with = "location")]
    pub from: Location,
    #[serde(serialize_with = "location")]
    pub to: Location,
    pub limit: Limit,
}

impl Compiler<'_, '_> {
    // A temporary Ref or RefMut can itself be borrowed. Its
    // destruction releases the dynamic borrow at a different point.
    fn guard_limit(&self, p: &Proven) -> Option<Interval> {
        let Fact::Result {
            dest,
            via: ResultPath::Temporary,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(result, start) = p.domain.witness else {
            return None;
        };
        let items = self.tcx.lang_items();
        let mut candidates = self
            .bwf
            .borrow_set
            .location_map()
            .iter()
            .enumerate()
            .filter(|(_, (_, bd))| bd.borrowed_place().as_local() == Some(dest.id.local));
        let (k, (&issue, bd)) = candidates.next()?;
        if candidates.next().is_some()
            || self.named(bd.borrowed_place()).is_some()
            || !self.raw.issued.contains(&(k as u32, loc(issue)))
        {
            return None;
        }
        self.straight(start, issue)?;
        let (_, producer, guard) = self.guard_route(&dest.id, issue)?;
        if producer != result {
            return None;
        }
        let (kind, trait_id) = match bd.kind() {
            BorrowKind::Shared => (LoanKind::Shared, items.deref_trait()?),
            BorrowKind::Mut {
                kind: MutBorrowKind::Default,
            } if guard.exclusive => (LoanKind::Mutable, items.deref_mut_trait()?),
            _ => return None,
        };
        let loan = Loan {
            source: dest.clone(),
            region: bd.region().as_u32(),
            kind,
            issue: format!("{issue:?}"),
            index: Some(k),
            receiver: None,
            reborrow_through: None,
            needs_mut: None,
            via: None,
        };
        let deref = self.consumer(issue, bd.assigned_place())?;
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(bb),
            ..
        } = self.term(deref)?
        else {
            return None;
        };
        if self.tcx.trait_of_assoc(func.const_fn_def()?.0)? != trait_id
            || args.len() != 1
            || args[0].node.place() != Some(bd.assigned_place())
        {
            return None;
        }
        let output = destination.as_local()?;
        let mut at = bb.start_location();
        for _ in 0..self.next.len() {
            let &[to] = self.next.get(&at)?.as_slice() else {
                return None;
            };
            if self.ends(issue, &loan, at, to) {
                let (through, call) = if let Some(TerminatorKind::Call {
                    func,
                    args,
                    target: Some(next),
                    ..
                }) = self.term(at)
                {
                    let arg = args.first()?.node.place()?;
                    let borrow = self.prior(arg, at)?;
                    let (dst, Rvalue::Ref(_, _, place)) = self.assignment(borrow)? else {
                        return None;
                    };
                    if *dst != arg
                        || place.local != output
                        || place.projection.as_slice() != [ProjectionElem::Deref]
                        || self.consumer(borrow, arg) != Some(at)
                        || next.start_location() != to
                    {
                        return None;
                    }
                    (vec![borrow], Some(self.callee(at, func)?))
                } else {
                    let (lhs, _) = self.assignment(at)?;
                    if kind != LoanKind::Mutable
                        || lhs.local != output
                        || lhs.projection.as_slice() != [ProjectionElem::Deref]
                    {
                        return None;
                    }
                    (vec![], None)
                };
                let limit = Limit::Guard {
                    guard,
                    deref,
                    through,
                    call,
                };
                return Some(Interval {
                    issue,
                    loan,
                    from: at,
                    to,
                    limit,
                });
            }
            if self.prev.get(&to)?.as_slice() != [at] {
                return None;
            }
            at = to;
        }
        None
    }
    // Match ergonomics can create a shared reborrow through an
    // unnamed reference. Rustc records its region but need not assign
    // a BorrowIndex. Resolve the source from the actual downcast.
    fn payload_limit(&self, p: &Proven) -> Option<Interval> {
        let Fact::Store {
            dest, origin: None, ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
            return None;
        };
        let (slot, Rvalue::Ref(r, BorrowKind::Shared, q)) = self.assignment(issue)? else {
            return None;
        };
        let [ProjectionElem::Deref, ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)] =
            q.projection.as_slice()
        else {
            return None;
        };
        let ty::ReVar(vid) = r.kind() else {
            return None;
        };
        if slot.as_local() != Some(dest.id.local)
            || dest.ty != Category::SharedRef
            || f.index() != 0
            || self.bwf.borrow_set.location_map().contains_key(&issue)
            || self.exposed.contains(&q.local)
            || self.named(Place::from(q.local)).is_some()
        {
            return None;
        }
        let &[borrow] = self.definitions.get(&q.local)?.as_slice() else {
            return None;
        };
        let (dst, Rvalue::Ref(_, BorrowKind::Shared, base)) = self.assignment(borrow)? else {
            return None;
        };
        if dst.as_local() != Some(q.local)
            || !self
                .mir
                .basic_blocks
                .dominators()
                .dominates(borrow.block, issue.block)
            || borrow.block == issue.block && borrow >= issue
        {
            return None;
        }
        let root = self.named(*base)?;
        let adt = base.ty(self.mir, self.tcx).ty.ty_adt_def()?;
        if !adt.is_enum() || adt.variant(*v).fields.len() != 1 {
            return None;
        }
        let variant = adt.variant(*v).name.to_string();
        let source = Named {
            id: PlaceId::new(self.tcx, *q),
            ty: Category::Value,
            components: vec![],
            name: format!("the value in {}’s {variant} variant", root.name),
        };
        let loan = Loan {
            source,
            receiver: Some(dest.clone()),
            index: None,
            region: vid.as_u32(),
            issue: format!("{issue:?}"),
            kind: LoanKind::Shared,
            needs_mut: None,
            via: None,
            reborrow_through: None,
        };
        let mut from = issue;
        for _ in 0..self.next.len() {
            let &[to] = self.next.get(&from)?.as_slice() else {
                return None;
            };
            if self.ends(issue, &loan, from, to) {
                let TerminatorKind::Call {
                    target: Some(next), ..
                } = self.term(from)?
                else {
                    return None;
                };
                if next.start_location() != to {
                    return None;
                }
                let id = self
                    .mir
                    .source_info(from)
                    .span
                    .ctxt()
                    .outer_expn()
                    .expn_data()
                    .macro_def_id?;
                let mac = [
                    "print", "println", "eprint", "eprintln", "format", "write", "writeln",
                ]
                .into_iter()
                .find(|m| {
                    self.tcx
                        .is_diagnostic_item(rustc_span::Symbol::intern(&format!("{m}_macro")), id)
                })?
                .to_owned();
                return Some(Interval {
                    issue,
                    loan,
                    from,
                    to,
                    limit: Limit::Payload {
                        root,
                        variant,
                        mac,
                        borrow,
                    },
                });
            }
            if self.prev.get(&to)?.as_slice() != [from] {
                return None;
            }
            from = to
        }
        None
    }
}

impl state::State<'_, '_> {
    pub(super) fn temporary_intervals(
        &mut self,
        c: &Compiler<'_, '_>,
        out: &mut [Proven],
        gaps: &mut Vec<Value>,
    ) {
        let exits = std::cell::OnceCell::new();
        for proof in out {
            if proof.execution.phrase.is_some() {
                continue;
            }
            let Some(interval) = c
                .guard_limit(proof)
                .or_else(|| c.payload_limit(proof))
            else {
                continue;
            };
            let Interval {
                issue,
                ref loan,
                from,
                to,
                ..
            } = interval;
            let Some(k) = loan.index else {
                let valid = matches!(&interval.limit,Limit::Payload{root,borrow,..} if
                    matches!(c.assignment(*borrow),Some((dst,Rvalue::Ref(_,BorrowKind::Shared,src))) if
                        dst.as_local()==Some(loan.source.id.local) && PlaceId::new(c.tcx,*src)==root.id))
                    && c.uses
                        .refs
                        .get(&loan.issue)
                        .is_some_and(|(at, vid, src, kind)| {
                            *at == issue
                                && *vid == loan.region
                                && *src == loan.source.id
                                && *kind == LoanKind::Shared
                        })
                    && c.raw.regions.get(&loan.region).is_some_and(|points| {
                        points.contains(&loc(from)) && !points.contains(&loc(to))
                    })
                    && c.real_edge(from, to)
                    && !c.bwf.borrow_set.location_map().contains_key(&issue);
                if valid {
                    proof.execution.interval = Some(interval)
                } else {
                    gaps.push(json!({"reason":"payload region mismatch","node":proof.node,"interval":interval}))
                }
                continue;
            };
            // Independent of the classifier's backwards region search.
            // Require membership in rustc's actual Borrows set before
            // the cut and its computed out-of-scope list on that edge.
            let retired = exits.get_or_init(|| {
                calculate_borrows_out_of_scope_at_location(
                    c.mir,
                    &c.bwf.region_inference_context,
                    &c.bwf.borrow_set,
                )
            });
            let valid = c
                .bwf
                .borrow_set
                .location_map()
                .get(&issue)
                .is_some_and(|b| {
                    b.region().as_u32() == loan.region
                        && matches!(
                            (b.kind(), loan.kind),
                            (BorrowKind::Shared, LoanKind::Shared)
                                | (
                                    BorrowKind::Mut {
                                        kind: MutBorrowKind::Default
                                    },
                                    LoanKind::Mutable
                                )
                        )
                        && loan.issue == format!("{issue:?}")
                        && PlaceId::new(c.tcx, b.borrowed_place()) == loan.source.id
                })
                && c.bwf.borrow_set.location_map().get_index_of(&issue) == Some(k)
                && c.real_edge(from, to)
                && self.in_scope(k, from, false)
                && !self.in_scope(k, to, false)
                && retired
                    .get(&to)
                    .is_some_and(|v| v.contains(&BorrowIndex::from_usize(k)))
                && match &interval.limit {
                    Limit::Payload { .. } => false,
                    Limit::Guard {
                        deref,
                        through,
                        call,
                        guard,
                    } => {
                        let source = c.mir.local_decls[loan.source.id.local].ty;
                        let shape = if guard.exclusive {
                            "RefCellRefMut"
                        } else {
                            "RefCellRef"
                        };
                        source.ty_adt_def().is_some_and(|d| {
                            c.tcx
                                .is_diagnostic_item(rustc_span::Symbol::intern(shape), d.did())
                        }) && matches!(c.term(*deref),Some(TerminatorKind::Call{destination,..}) if
                        match (through.as_slice(),call){
                            ([],None)=>loan.kind==LoanKind::Mutable && matches!(c.assignment(from),
                                Some((lhs,_)) if destination.as_local()==Some(lhs.local) && lhs.projection.as_slice()==[ProjectionElem::Deref]),
                            ([read],Some(name))=>matches!(c.assignment(*read),Some((receiver,Rvalue::Ref(_,_,q))) if
                                destination.as_local()==Some(q.local) && q.projection.as_slice()==[ProjectionElem::Deref] &&
                                matches!(c.term(from),Some(TerminatorKind::Call{func,args,target:Some(bb),..})
                                    if args.first().and_then(|arg|arg.node.place())==Some(*receiver) && bb.start_location()==to &&
                                        c.callee(from,func).as_ref()==Some(name))),
                            _=>false
                        })
                    }
                };
            if !valid {
                gaps.push(json!({"reason":"temporary interval mismatch","node":proof.node,"interval":interval}));
                continue;
            }
            proof.execution.interval = Some(interval);
        }
    }
}
