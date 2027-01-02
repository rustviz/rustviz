//! A second check of the nouns in the sentences. Start at the
//! installation and follow the actual operands, not a proposed
//! label or the claims attached to arrows. In particular knowing
//! which inputs a call requires cannot identify its referent.
use super::*;

enum Base {
    Literal,
    Place(Slot),
    Result(Id),
}

struct Delivery {
    source: Base,
    adjusted: bool,
    reborrow: bool,
}

impl Delivery {
    fn of(h: &Facts<'_>, mut receipt: Id) -> Result<Self> {
        let mut adjusted = false;
        let mut reborrow = false;
        let source = loop {
            let id = match h.events[receipt].action {
                Action::Enter { slot } => break Base::Place(slot),
                Action::Write {
                    input: Input::Constant,
                    ..
                } => break Base::Literal,
                Action::Write {
                    input: Input::From(k),
                    ..
                } if k < receipt => k,
                _ => bail!("no pointer installation"),
            };
            adjusted |= h.shared.slices.contains(&id);
            receipt = match h.events[id].action {
                Action::Call { .. } => break Base::Result(id),
                Action::Read { receipt: k, .. } if k < id => k,
                Action::Borrow {
                    source,
                    access,
                    receipt: k,
                    ..
                } if k < id => {
                    if !access.through {
                        break Base::Place(source.slot);
                    }
                    reborrow = true;
                    k
                }
                _ => bail!("no pointer delivery"),
            };
        };
        Ok(Self {
            source,
            adjusted,
            reborrow,
        })
    }

    // A reborrow restricts *p by direct use of the pointer in p.
    // Its restriction on the original owner can be due to a call.
    fn signature(&self, through: bool) -> Option<Id> {
        match self.source {
            Base::Result(call) if !through || !self.reborrow => Some(call),
            _ => None,
        }
    }
}

pub(super) struct Wording<'a> {
    pub file: &'a File,
    pub f: &'a Function,
    pub h: &'a Facts<'a>,
}

impl Wording<'_> {
    fn name(&self, k: Id) -> Result<String> {
        callee(self.file, self.f, self.h, k)
    }

    pub(super) fn points_to(&self, a: &Answer, target: &Referent) -> Result<bool> {
        let State::Full(receipt) = a.state else {
            return Ok(false);
        };
        let Self { f, h, .. } = self;
        let Some(r) = h.shared.references.get(&receipt) else {
            return Ok(false);
        };
        let Delivery {
            source,
            adjusted,
            reborrow,
        } = Delivery::of(h, receipt)?;
        let ty = &f.bindings[r.slot].ty;
        let address = h.shared.targets.get(&receipt);
        let object = address.map(|p| p.root);
        if let Some((expected, _)) = h.referents.get(&receipt) {
            let place = address.context("missing projected referent")?;
            let base = match source {
                Base::Place(s) => s == place.root && place.call.is_none(),
                Base::Result(k) => Some(k) == place.call,
                Base::Literal => false,
            };
            let valid = if adjusted {
                *ty == Kind::STR
                    && match (expected, target) {
                        (Referent::Local(a), Referent::LocalSlice(b)) => a == b,
                        (Referent::External(Ground::Str, _), _) => expected == target,
                        _ => false,
                    }
            } else {
                expected == target
            };
            return Ok(base && !place.path.is_empty() && valid);
        }
        if adjusted && *ty != Kind::STR {
            return Ok(false);
        }
        Ok(match source {
            Base::Literal => {
                object.is_none()
                    && !adjusted
                    && !reborrow
                    && *ty == Kind::STR
                    && target == &Referent::Literal
            }
            Base::Place(slot) => {
                let b = &f.bindings[slot];
                object == Some(slot)
                    && match (&b.ty, target) {
                        (Kind::Shared(t) | Kind::Mutable(t), Referent::External(u, name))
                            if slot < f.parameters && *name == b.label =>
                        {
                            if adjusted {
                                *t == Ground::String && *u == Ground::Str
                            } else {
                                t == u
                            }
                        }
                        (Kind::Value(_), Referent::Local(name)) => !adjusted && *name == b.label,
                        (Kind::Value(Ground::String), Referent::LocalSlice(name)) => {
                            adjusted && *name == b.label
                        }
                        _ => false,
                    }
            }
            Base::Result(call) => {
                let Action::Call { ref result, .. } = h.events[call].action else {
                    unreachable!()
                };
                // Check that the object used for accesses starts
                // with an installation of this same result.
                let root = object.context("missing result place")?;
                ensure!(
                    address.and_then(|p| p.call) == Some(call),
                    "different first delivery"
                );
                ensure!(
                    h.shared
                        .references
                        .values()
                        .any(|p| p.slot == root && p.origin == Origin::Result(call)),
                    "different result behind reference"
                );
                let name = self.name(call)?;
                match target {
                    Referent::Result(v) => !adjusted && !reborrow && result == ty && *v == name,
                    Referent::ResultSlice(v) => {
                        adjusted
                            && !reborrow
                            && *result == Kind::Shared(Ground::String)
                            && *v == name
                    }
                    Referent::Reborrow(v) => {
                        reborrow && matches!(result, Kind::Mutable(_)) && *v == name
                    }
                    _ => false,
                }
            }
        })
    }

    pub(super) fn owners(
        &self,
        receipt: Id,
        issue: Id,
    ) -> Result<Option<crate::steps::words::WouldKeep>> {
        let Base::Result(call) = Delivery::of(self.h, receipt)?.source else {
            return Ok(None);
        };
        let origin = Origin::Result(call);
        let required = self.h.issues(&origin)?;
        if !required.contains(&issue) {
            return Ok(None);
        }
        let mut seen = BTreeSet::new();
        let mut owners = vec![];
        for &k in required {
            let Action::Borrow { source, access, .. } = self.h.events[k].action else {
                bail!("missing result loan")
            };
            if seen.insert((source.slot, access.through)) {
                owners.push(crate::steps::audit::borrowed_name(
                    &self.f.bindings[source.slot].label,
                    access.through,
                ));
            }
        }
        let Action::Call { path, .. } = self.h.events[call].action else {
            bail!("missing supplier call")
        };
        let name = fragment(self.file, path).context("missing supplier path")?;
        Ok(Some(crate::steps::words::WouldKeep {
            signature: if name.starts_with('[') && name.ends_with(']') {
                None
            } else {
                Some(self.name(call)?)
            },
            owners,
            alternatives: vec![],
        }))
    }

    // The signature is a property of the actual supplying chain.
    // A required lifetime alone cannot identify that call.
    pub(super) fn supplied_by(&self, receipt: Id, through: bool) -> Result<Option<String>> {
        Delivery::of(self.h, receipt)?
            .signature(through)
            .map(|call| self.name(call))
            .transpose()
    }
}

// The action crossing the required issue supplies the subject
// and date of the loss. A replacement can start with destruction
// before the corresponding write. A reservation is earlier than
// its completion, possibly on another source line.
impl Wording<'_> {
    pub(super) fn loss(&self, loss: Loss, owner: Slot) -> Result<(Why, bool, usize)> {
        let events = self.h.events;
        let part = |k: Id| {
            events[k]
                .action
                .selection()
                .map(|(_, s)| s.spelling.clone())
        };
        Ok(match loss {
            Loss::Move(i) => (Why::Move(part(i)), false, events[i].row),
            Loss::Close(s) => (Why::End, false, self.f.bindings[s].scope.last),
            Loss::Read(i) => (
                Why::Read(part(i)),
                matches!(events[i].action, Action::Load { .. }),
                events[i].row,
            ),
            Loss::Update(i) | Loss::Replace(i) => {
                let (through, at, field) = events[i..]
                    .iter()
                    .find_map(|e| match e.action {
                        Action::WriteField {
                            target, ref field, ..
                        } if target.slot == owner => {
                            Some((false, e.row, Some(field.spelling.clone())))
                        }
                        Action::Write { target, rhs, .. } if target.slot == owner => {
                            Some((false, rhs.last, None))
                        }
                        Action::Store { target, rhs, .. } if target.slot == owner => Some((
                            true,
                            rhs.last,
                            e.action.destination_field().map(|s| s.spelling.clone()),
                        )),
                        _ => None,
                    })
                    .context("no write to this owner")?;
                (
                    if matches!(loss, Loss::Update(_)) {
                        Why::Update(field)
                    } else {
                        Why::Assignment(field)
                    },
                    through,
                    at,
                )
            }
            Loss::Borrow(i) | Loss::SharedBorrow(i) | Loss::Reservation(i) => {
                let Action::Borrow { access, source, .. } = events[i].action else {
                    bail!("missing conflicting loan")
                };
                let verb = match access.kind {
                    BorrowKind::Mutable => Why::Borrow(part(i)),
                    BorrowKind::Shared if source.date().first != events[i].row => {
                        let call = self
                            .h
                            .shared
                            .arguments
                            .get(&i)
                            .context("formatting call")?
                            .call;
                        ensure!(
                            matches!(
                                events[call].action,
                                Action::Call {
                                    format: Some(_),
                                    ..
                                }
                            ) && events[call - 1].row == events[i].row,
                            "wrong formatting date"
                        );
                        Why::Formatting(part(i))
                    }
                    BorrowKind::Shared => Why::SharedBorrow(part(i)),
                    BorrowKind::Reserved => Why::Reservation(part(i)),
                };
                (verb, access.through, events[i].row)
            }
            Loss::Activation(i) => {
                let Action::Call { path, ref args, .. } = events[i].action else {
                    bail!("missing activation")
                };
                let (through, row, field) =
                    args.iter()
                        .find_map(|arg| {
                            let Input::From(k) = *arg else { return None };
                            let Action::Borrow { source, access, .. } = events[k].action else {
                                return None;
                            };
                            (source.slot == owner && access.kind == BorrowKind::Reserved)
                                .then_some((access.through, source.date().first, part(k)))
                        })
                        .context("missing earlier reservation")?;
                let end = events[i - 1].row;
                let mention =
                    path.first < end || row < end && (through || !self.h.turns.is_empty());
                (
                    Why::Activation {
                        call: mention.then(|| self.name(i)).transpose()?,
                        field,
                    },
                    through,
                    end,
                )
            }
        })
    }
}
