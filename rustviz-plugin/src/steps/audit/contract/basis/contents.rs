//! Recover the object behind a starred dot from the chain of
//! deliveries. Keep the last description of each object even if
//! the address was handed on and an earlier name has gone away.
use super::*;
use chains::Sources;
use history::Subject;
use written::Place;

pub(super) struct Objects {
    pub contents: BTreeMap<Id, Contents>,
    pub writable: BTreeMap<Id, Vec<Contents>>,
    pub indirect: BTreeMap<Id, (Pointee, Option<Site>)>,
    pub targets: BTreeMap<Id, Subject>,
}

impl Sources {
    // A root issue can itself be through an incoming pointer.
    // Follow any moves of that pointer back to the parameter.
    fn address(&self, receipt: Id) -> Result<Subject> {
        let origin = self
            .references
            .get(&receipt)
            .context("untraceable pointer")?
            .origin;
        match origin {
            Origin::Parameter(slot) => Ok(Subject::root(slot)),
            Origin::Literal => bail!("no object for a literal"),
            Origin::Issue(head) => {
                let root = &self.loans[&self.paths[&head][0]];
                match self.references.get(&root.receipt).map(|r| r.origin) {
                    None => Ok(root.place()),
                    Some(Origin::Parameter(slot)) => Ok(Subject::root(slot)),
                    _ => bail!("missing root of pointer"),
                }
            }
        }
    }
}

impl Basis<'_> {
    pub(super) fn objects(
        &self,
        sources: &Sources,
        forwarded: &BTreeMap<Id, Vec<Forward>>,
        children: &[Vec<members::Child>],
    ) -> Result<Objects> {
        let f = self.f;
        use Action::*;
        let mut latest = vec![None; f.bindings.len()];
        // The child log already identifies each installation.
        // Only a write through a pointer or a mutable call can
        // supersede one without installing a new receipt.
        let mut opaque = BTreeMap::<Subject, Id>::new();
        let mut contents = BTreeMap::new();
        let mut writable = BTreeMap::new();
        let mut indirect = BTreeMap::new();
        // The object named beside a reference and the one reached
        // through it in a later operation must be the same.
        let mut targets = BTreeMap::new();
        for (&receipt, r) in &sources.references {
            if r.origin != Origin::Literal {
                targets.insert(receipt, sources.address(receipt)?);
            }
        }
        let address = |receipt| targets.get(&receipt).copied().context("missing object");
        for (id, e) in self.events.iter().enumerate() {
            let current = |place: Subject| -> Result<Contents> {
                let whole = latest[place.slot].context("no current contents")?;
                let since = match place.field {
                    Some(i) if !children[place.slot].is_empty() => {
                        let child = children[place.slot].get(i).context("missing address")?;
                        let State::Full(k) = child.before(id)? else {
                            bail!("no contents in field")
                        };
                        [place, Subject::root(place.slot)]
                            .into_iter()
                            .filter_map(|p| opaque.get(&p).copied())
                            .fold(k, Id::max)
                    }
                    _ => whole,
                };
                Ok(Contents {
                    root: place.slot,
                    field: place.field,
                    since,
                })
            };
            let mut need = None;
            match &e.action {
                Enter { slot } => latest[*slot] = Some(id),
                WriteField { target, .. } | Write { target, .. }
                    if !reference(&f.bindings[target.slot].ty) =>
                {
                    latest[target.slot] = Some(id);
                }
                Read { source, .. } if reference(&f.bindings[source.slot].ty) => {}
                Load {
                    source, receipt, ..
                }
                | Store {
                    target: source,
                    receipt,
                    ..
                }
                | DropThrough {
                    target: source,
                    receipt,
                } => {
                    let v = &f.bindings[source.slot];
                    let root = address(*receipt)?;
                    let owner = &f.bindings[root.slot];
                    let ty = match &v.ty {
                        Kind::Mutable(t) => Kind::Value(t.clone()),
                        Kind::Shared(t) if matches!(e.action, Load { .. }) => {
                            Kind::Value(t.clone())
                        }
                        _ => bail!("access without permission"),
                    };
                    let label = if let Some(index) = root.field {
                        let Origin::Issue(issued) = sources.references[receipt].origin else {
                            bail!("missing field borrow")
                        };
                        let Borrow {
                            field: Some(selection),
                            ..
                        } = &self.events[sources.paths[&issued][0]].action
                        else {
                            bail!("missing referent")
                        };
                        ensure!(
                            ty == selection.ty && index == selection.index,
                            "different field referent"
                        );
                        Some(format!("{}.{}", owner.label, owner.members[index].name))
                    } else if reference(&owner.ty) {
                        // A path can reach a pointer slot as its
                        // root only at an external input above.
                        None
                    } else {
                        ensure!(ty == owner.ty, "different referent types");
                        Some(owner.label.clone())
                    };
                    match &e.action {
                        Load { result, direct, .. } => {
                            ensure!(!takes(&ty) && *result == ty, "indirect move");
                            let named = match self.events.get(id + 1).map(|e| &e.action) {
                                Some(Write {
                                    target,
                                    input: Input::From(k),
                                }) if *k == id && target.token == f.bindings[target.slot].token => {
                                    ensure!(f.bindings[target.slot].ty == ty, "wrong receipt type");
                                    Some(target.slot)
                                }
                                _ => None,
                            };
                            ensure!(*direct == named, "missing or invented direct receipt");
                        }
                        Store {
                            input: Input::From(k),
                            ..
                        } => ensure!(
                            supply(f, self.events, *k)? == &ty,
                            "wrong contents delivered"
                        ),
                        DropThrough { .. } => ensure!(drops(&ty), "unnecessary indirect drop"),
                        _ => {}
                    }
                    indirect.insert(
                        id,
                        (
                            Pointee {
                                pointer: v.label.clone(),
                                owner: label,
                            },
                            (!reference(&owner.ty)).then_some(owner.token),
                        ),
                    );
                    need = Some(current(root)?);
                    if matches!(e.action, Store { .. }) {
                        opaque.insert(root, id);
                        latest[root.slot] = Some(id)
                    }
                }
                Read {
                    source: Place { slot, .. },
                    receipt,
                    ..
                }
                | Drop {
                    value: receipt,
                    cause: Cause::Exit(slot) | Cause::Replace(slot) | Cause::Field { slot, .. },
                } => {
                    let place = match &e.action {
                        Read { source, field, .. } => source.subject(field.as_ref()),
                        Drop {
                            cause: Cause::Field { index, .. },
                            ..
                        } => Subject::member(*slot, *index),
                        _ => Subject::root(*slot),
                    };
                    let from = current(place)?;
                    if from.since != *receipt {
                        need = Some(from)
                    }
                    if place.field.is_none()
                        && !matches!(
                            e.action,
                            Read {
                                mode: Mode::Copy | Mode::Update,
                                ..
                            }
                        )
                    {
                        latest[*slot] = None
                    }
                }
                Call { args, .. } => {
                    let mut grants = Vec::new();
                    let mut fields = BTreeMap::<Slot, BTreeSet<Option<usize>>>::new();
                    for input in args {
                        let Input::From(k) = *input else { continue };
                        let root = match self.events[k].action {
                            Borrow {
                                source,
                                receipt,
                                access,
                                ref field,
                            } => {
                                let kind = forwarded
                                    .get(&k)
                                    .and_then(|v| v.last())
                                    .map_or(access.kind, |step| step.kind);
                                if kind == BorrowKind::Shared {
                                    continue;
                                }
                                if access.through {
                                    address(receipt)?
                                } else {
                                    source.subject(field.as_ref())
                                }
                            }
                            Read {
                                source,
                                receipt,
                                mode: Mode::Move,
                                field: None,
                            } if matches!(f.bindings[source.slot].ty, Kind::Mutable(_)) => {
                                address(receipt)?
                            }
                            _ => continue,
                        };
                        let family = fields.entry(root.slot).or_default();
                        ensure!(
                            (family.is_empty() || root.field.is_some())
                                && !family.contains(&None)
                                && family.insert(root.field),
                            "two mutable arguments overlap"
                        );
                        grants.push(current(root)?);
                    }
                    if !grants.is_empty() {
                        for old in &grants {
                            opaque.insert(
                                Subject {
                                    slot: old.root,
                                    field: old.field,
                                },
                                id,
                            );
                            latest[old.root] = Some(id);
                        }
                        writable.insert(id, grants);
                    }
                }
                _ => {}
            }
            if let Some(now) = need {
                contents.insert(id, now);
            }
        }
        Ok(Objects {
            contents,
            writable,
            indirect,
            targets,
        })
    }
}
