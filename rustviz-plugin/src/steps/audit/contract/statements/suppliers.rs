//! A second check of the nouns in the sentences. Start at the
//! installation and follow the actual operands, not a proposed
//! label or the claims attached to arrows. In particular knowing
//! which inputs a call requires cannot identify its referent.
use super::*;

enum Base {
    Literal,
    Place(Slot),
    Result(Id),
    Element(Id),
}

struct Delivery {
    source: Base,
    adjusted: bool,
    reborrow: bool,
}

impl Delivery {
    fn of(f: &Function, h: &Facts<'_>, mut receipt: Id) -> Result<Self> {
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
                Action::Call { .. } if elements::copy(f, &h.events, receipt)?.is_some() => {
                    break Base::Element(id)
                }
                Action::Call { .. } => break Base::Result(id),
                Action::Read { receipt: k, .. } if k < id => k,
                Action::Borrow {
                    source,
                    access,
                    receipt: k,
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
    pub builds: &'a BTreeMap<Id, Diamond>,
    pub file: &'a File,
    pub f: &'a Function,
    pub h: &'a Facts<'a>,
}

impl Wording<'_> {
    fn name(&self, k: Id) -> Result<String> {
        let Action::Call { path, .. } = self.h.events[k].action else {
            bail!("missing call behind name")
        };
        Ok(spelling(
            fragment(self.file, path).context("missing name")?,
            self.f,
        ))
    }

    fn pending(&self, k: Id) -> Result<String> {
        let Action::Call { path, .. } = self.h.events[k].action else {
            bail!("missing pending operand")
        };
        if fragment(self.file, path)
            .is_some_and(|text| text.starts_with('[') && text.ends_with(']'))
        {
            return Ok(format!("the brackets on L{}", path.first));
        }
        self.name(k)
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
        } = Delivery::of(f, h, receipt)?;
        let ty = &f.bindings[r.slot].ty;
        let object = h.targets.get(&receipt).copied();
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
            Base::Element(call) => {
                let (_, p) =
                    elements::copy(f, &h.events, call + 1)?.context("no projected assignment")?;
                let root = p.context("no receiver for a reference")?;
                let (crate::steps::words::Receipt::Element(copy), _) =
                    elements::receipt(self.file, f, &h.events, call, p)?
                else {
                    bail!("no indexed source")
                };
                !adjusted
                    && !reborrow
                    && copy.reference
                    && object == Some(root.slot)
                    && r.origin == Origin::Element(call)
                    && target == &Referent::Element(copy.owner)
            }
            Base::Result(call) => {
                let Action::Call { ref result, .. } = h.events[call].action else {
                    unreachable!()
                };
                // Check that the object used for accesses starts
                // with an installation of this same result.
                let root = object.context("missing result place")?;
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
        let Base::Result(call) = Delivery::of(self.f, self.h, receipt)?.source else {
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
            let Action::Borrow { source, .. } = self.h.events[k].action else {
                bail!("missing result loan")
            };
            if seen.insert(source.slot) {
                owners.push(self.f.bindings[source.slot].label.clone());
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
        }))
    }

    // Reconstruct the list from the demands at this particular
    // break. A name can require two loans of the same owner. A call
    // can be waiting for two occurrences of the same operand.
    pub(super) fn holders(&self, a: &Answer, rule: &Restriction, shared: &[String]) -> Result<()> {
        let Self { f, h, .. } = self;
        let mut by_name = BTreeSet::new();
        let mut by_call = BTreeSet::new();
        let mut readers = shared.iter();
        let mut borrowers = rule.mutable.iter().flat_map(|(names, _)| names);
        let mut indirect = false;
        let mut signature = None;
        let mut kind = None;
        for d in &a.demands {
            let Action::Borrow { access, .. } = h.events[d.issue].action else {
                bail!("missing borrow")
            };
            ensure!(rule.through == access.through, "wrong borrowed place");
            let exclusive = access.kind == BorrowKind::Mutable;
            let expected = match d.by {
                Holder::Named { slot, receipt } => {
                    let r = h.shared.references.get(&receipt);
                    indirect |= exclusive
                        && (r.is_none_or(|r| r.origin != Origin::Issue(d.issue))
                            || !matches!(f.bindings[slot].ty, Kind::Mutable(_)));
                    if !by_name.insert(slot) {
                        continue;
                    }
                    let label = &f.bindings[slot].label;
                    let supplier = if r.is_some() {
                        Delivery::of(f, h, receipt)?.signature(access.through)
                    } else {
                        None
                    };
                    match supplier {
                        Some(call) if exclusive && a.demands.len() == 1 => {
                            signature = Some(self.name(call)?);
                            label.clone()
                        }
                        Some(call) => format!("{label} (from {})", self.name(call)?),
                        None => label.clone(),
                    }
                }
                Holder::Argument { call, operand } => {
                    let weakened = h
                        .shared
                        .forwarded
                        .get(&operand)
                        .and_then(|steps| steps.last())
                        .is_some_and(|x| x.kind == BorrowKind::Shared);
                    indirect |= exclusive && (operand != d.issue || weakened);
                    if !by_call.insert(call) {
                        continue;
                    }
                    self.pending(call)?
                }
                Holder::Contribution { build, .. } => {
                    indirect |= exclusive;
                    if !by_call.insert(build) {
                        continue;
                    }
                    self.builds
                        .get(&build)
                        .context("assembly without name")?
                        .label
                        .clone()
                }
                Holder::Lifetime { slot, argument, .. } => {
                    if let Some((_, call)) = argument {
                        if !by_call.insert(call) {
                            continue;
                        }
                        self.pending(call)?
                    } else {
                        if !by_name.insert(slot) {
                            continue;
                        }
                        f.bindings[slot].label.clone()
                    }
                }
                Holder::Parameter { slot } => {
                    ensure!(slot < f.parameters, "not an input lifetime");
                    if !by_name.insert(slot) {
                        continue;
                    }
                    f.bindings[slot].label.clone()
                }
                Holder::Tested { .. }
                | Holder::Element { .. }
                | Holder::Storage { .. }
                | Holder::Replaced { .. } => {
                    bail!("no such holder at a break")
                }
            };
            let named = match d.by {
                Holder::Named { slot, .. }
                | Holder::Lifetime {
                    slot,
                    argument: None,
                    ..
                }
                | Holder::Parameter { slot } => Some(slot),
                _ => None,
            };
            let expected = if named.is_some_and(|slot| {
                a.demands
                    .iter()
                    .any(|x| x.issue == d.issue && x.by == Holder::Parameter { slot })
            }) {
                format!("the lifetime of {expected}")
            } else {
                expected
            };
            let actual = if access.kind == BorrowKind::Shared {
                readers.next()
            } else {
                ensure!(
                    kind.get_or_insert(access.kind) == &access.kind,
                    "mixed mutable loans"
                );
                borrowers.next()
            };
            ensure!(actual == Some(&expected), "wrong or missing holder");
        }
        ensure!(
            readers.next().is_none()
                && borrowers.next().is_none()
                && rule.mutable.as_ref().map(|(_, k)| *k) == kind,
            "extra holder or wrong borrow kind"
        );
        ensure!(
            rule.indirect == indirect && rule.signature == signature,
            "wrong borrow explanation"
        );
        Ok(())
    }
}

// The action crossing the required issue supplies the subject
// and date of the loss. A replacement can start with destruction
// before the corresponding write. A reservation is earlier than
// its completion, possibly on another source line.
impl Wording<'_> {
    pub(super) fn loss(&self, loss: Loss, owner: Slot) -> Result<(Why, bool, usize)> {
        let events = self.h.events;
        Ok(match loss {
            Loss::Move(i) => (Why::Move, false, events[i].row),
            Loss::Close(s) => (Why::End, false, self.f.bindings[s].scope.last),
            Loss::Read(i) => (
                Why::Read,
                matches!(events[i].action, Action::Load { .. }),
                events[i].row,
            ),
            Loss::Update(i) | Loss::Replace(i) => {
                let (through, at) = events[i..]
                    .iter()
                    .find_map(|e| match e.action {
                        Action::Write { target, .. } if target.slot == owner => {
                            Some((false, target.token.first))
                        }
                        Action::Store { target, .. } if target.slot == owner => {
                            Some((true, target.token.first))
                        }
                        _ => None,
                    })
                    .context("no write to this owner")?;
                (
                    if matches!(loss, Loss::Update(_)) {
                        Why::Update
                    } else {
                        Why::Assignment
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
                    BorrowKind::Mutable => Why::Borrow,
                    BorrowKind::Shared => Why::SharedBorrow,
                    BorrowKind::Reserved => Why::Reservation,
                };
                (verb, access.through, source.token.first)
            }
            Loss::Activation(i) => {
                let Action::Call { path, ref args, .. } = events[i].action else {
                    bail!("missing activation")
                };
                let (through, row) = args
                    .iter()
                    .find_map(|arg| {
                        let Input::From(k) = *arg else { return None };
                        let Action::Borrow { source, access, .. } = events[k].action else {
                            return None;
                        };
                        (source.slot == owner && access.kind == BorrowKind::Reserved)
                            .then_some((access.through, source.token.first))
                    })
                    .context("missing earlier reservation")?;
                let end = events[i - 1].row;
                let mention =
                    path.first < end || row < end && (through || !self.h.turns.is_empty());
                (
                    if through && self.f.bindings[owner].mutable {
                        Why::Checked(self.name(i)?)
                    } else {
                        Why::Activation(mention.then(|| self.name(i)).transpose()?)
                    },
                    through,
                    end,
                )
            }
        })
    }
}
