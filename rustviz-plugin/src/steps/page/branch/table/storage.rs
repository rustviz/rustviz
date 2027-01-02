//! The closing pointer pays only for the issues that expire with
//! its storage. The first loan of the object can still have users
//! even on an arrival with no such payment.
use super::super::{Fact, Word};
use super::*;
use crate::steps::words::{Claim, KeptBy, Lent, Survival};
use history::{AcrossStorage, Holder};

pub(super) struct Run {
    pub issues: BTreeSet<Id>,
}

pub(super) struct Object {
    // The first place can differ from the incoming parameter.
    // All the pairs on this arrival are required together.
    pub bases: BTreeSet<(Slot, Slot)>,
    pub sources: BTreeMap<Id, Vec<Site>>,
    grants: Lent,
}

pub(super) struct Need {
    pub at: Site,
    pub issues: BTreeSet<Id>,
    pub value: bool,
}

#[derive(Default)]
pub(super) struct Retirement {
    pub runs: On<Run>,
    pub objects: On<Object>,
    pub needed: BTreeMap<KeptBy, On<Need>>,
}

impl Retirement {
    pub fn observe(
        &mut self,
        h: &History,
        f: &Function,
        r: Row,
        at: Id,
        issues: BTreeSet<Id>,
        across: &AcrossStorage,
    ) -> Result<()> {
        let mut owners = BTreeSet::new();
        let mut outside = BTreeMap::new();
        let mut sources = BTreeMap::new();
        let mut users = BTreeMap::new();
        let later = h.events[at + 1..]
            .iter()
            .filter_map(|e| match e.action {
                Action::Read { receipt, .. }
                | Action::Load { receipt, .. }
                | Action::Borrow { receipt, .. }
                | Action::DropThrough { receipt, .. }
                | Action::Store { receipt, .. } => Some(receipt),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        for (&id, holders) in across {
            let roots = h.shared.roots(id).collect::<BTreeSet<_>>();
            for &root in &roots {
                let base = &h.shared.loans[&root];
                // The earliest public issue can be a reborrow on a
                // local which received an incoming pointer by move.
                let owner = if f.bindings[base.owner].ty.is_mutable_reference() {
                    h.shared
                        .referent(base.receipt)
                        .context("missing incoming address")?
                } else {
                    base.owner
                };
                owners.insert((owner, base.owner));
                outside
                    .entry((owner, base.owner, base.field))
                    .or_insert(root);
            }
            let Action::Borrow { source, .. } = h.events[id].action else {
                bail!("missing reborrow")
            };
            let mut tokens = vec![source.token];
            if let Some((_, field)) = h.events[id].action.selection() {
                tokens.extend(field.tokens());
            }
            for &outer in roots.iter().filter(|&&k| k != id) {
                if let Some((p, field)) = h.events[outer].action.selection() {
                    tokens.push(p.token);
                    tokens.extend(field.tokens());
                }
            }
            sources.insert(id, tokens);
            for &by in holders {
                let (user, site, value) = match by {
                    Holder::Named { slot, receipt } => (
                        KeptBy::Name(slot),
                        f.bindings[slot].token,
                        later.contains(&receipt),
                    ),
                    Holder::Parameter { slot }
                    | Holder::Lifetime {
                        slot,
                        argument: None,
                        ..
                    } => (KeptBy::Name(slot), f.bindings[slot].token, false),
                    Holder::Argument { call, .. }
                    | Holder::Lifetime {
                        argument: Some((_, call)),
                        ..
                    } => {
                        let Action::Call { path, .. } = h.events[call].action else {
                            bail!("missing pending call")
                        };
                        (
                            KeptBy::Call(path.start),
                            path,
                            matches!(by, Holder::Argument { .. }),
                        )
                    }
                    _ => bail!("payment in place of a reader"),
                };
                let n = users.entry(user).or_insert_with(|| Need {
                    at: site,
                    issues: BTreeSet::new(),
                    value: false,
                });
                n.value |= value;
                n.issues.insert(id);
            }
        }
        for (by, need) in users {
            self.needed.entry(by).or_default().put(r, need)?;
        }
        ensure!(!owners.is_empty(), "missing loans at storage end");
        ensure!(
            issues.iter().all(|i| sources.contains_key(i)),
            "storage without a surviving issue"
        );
        // An initial borrow of the whole is one grant, even if its
        // borrower lends two fields. Independent borrows of two
        // fields, including through one pointer, are two grants.
        let qualified = outside.len() > 1 && owners.len() == 1;
        let grants = outside
            .into_iter()
            .map(|((owner, place, field), k)| {
                if field.is_none() && f.bindings[owner].ty.is_mutable_reference() {
                    qualified.then(|| format!("*{}", f.bindings[place].label))
                } else {
                    Some(super::loan_name(f, h, k))
                }
            })
            .collect();
        self.objects.put(
            r,
            Object {
                bases: owners,
                grants,
                sources,
            },
        )?;
        if !issues.is_empty() {
            self.runs.put(r, Run { issues })?;
        }
        Ok(())
    }

    fn payment(&self, t: &Table<'_>, slot: Slot, local: Option<Row>, all: Ways) -> Option<Fact> {
        if let Some(r) = local {
            let issues = &self.runs.get(r)?.issues;
            let first = t.payments.until[r.0][issues.first().unwrap()];
            return Some(Fact::Storage(first, issues.len()));
        }
        let paid = self.runs.ways;
        if let Some(n) = self
            .runs
            .unanimous(|_, run| (paid == all).then_some(run.issues.len()))
        {
            return Some(Fact::StorageAt(slot, n));
        }
        let n = self.runs.iter().map(|(_, run)| run.issues.len()).sum();
        Some(if self.objects.ways == paid {
            Fact::StorageOn(slot, n, paid)
        } else {
            Fact::StorageAcross(slot, n, paid, self.objects.ways)
        })
    }

    // A payment needs the site of every retiring reborrow. For a
    // reason use only the relevant ones. When none supplies that
    // user, keep the original issue which actually accounts for it.
    fn links(&self, r: Row, object: &Object, users: &[KeptBy], primary: bool) -> Vec<Site> {
        let charges = self.runs.get(r).map(|run| &run.issues);
        let mut cited = BTreeSet::new();
        if primary {
            match charges {
                Some(ids) if object.bases.len() == 1 => cited.extend(ids.iter().copied()),
                _ => cited.extend(object.sources.keys().copied()),
            }
        }
        let mut sites = vec![];
        for k in users {
            let n = self.needed[k].get(r).unwrap();
            sites.push(n.at);
            if let Some(due) = charges.filter(|ids| !ids.is_disjoint(&n.issues)) {
                cited.extend(n.issues.intersection(due).copied());
            } else {
                cited.extend(n.issues.iter().copied());
            }
        }
        cited
            .into_iter()
            .flat_map(|i| object.sources[&i].iter().copied())
            .chain(sites)
            .collect()
    }

    /// Only names present on every visit with a surviving need
    /// can share its verb. Each proper subset gets its own reason.
    pub fn words(
        &self,
        t: &Table<'_>,
        f: &Function,
        slot: Slot,
        at: Date,
        local: Option<Row>,
    ) -> Vec<Word> {
        let crossing = local.map_or_else(|| t.crossing(at), Row::bit);
        let Some(payment) = self.payment(t, slot, local, crossing) else {
            return vec![];
        };
        let support = self.objects.ways & crossing;
        let mut common = Vec::new();
        let mut other = Vec::new();
        for class in conjoin(
            self.needed
                .iter()
                .map(|(&who, ds)| ((), ds.ways & crossing, who)),
        ) {
            if class.support == support {
                common = class.names;
            } else {
                other.push((
                    Fact::StorageFor(slot, class.support),
                    class.support,
                    class.names,
                ));
            }
        }
        let main = (payment, support, common);
        std::iter::once(main)
            .chain(other)
            .map(|(fact, on, users)| {
                let primary = fact == payment;
                let mut owners = BTreeSet::new();
                let mut pieces = Vec::new();
                for (r, obj) in self.objects.iter().filter(|(r, _)| on & r.bit() != 0) {
                    owners.insert((
                        obj.bases.iter().map(|&(s, _)| s).collect::<Vec<_>>(),
                        &obj.grants,
                    ));
                    let names = obj
                        .bases
                        .iter()
                        .flat_map(|&(owner, place)| [owner, place])
                        .map(|s| f.bindings[s].token);
                    for link in names.chain(self.links(r, obj, &users, primary)) {
                        if !pieces.contains(&link) {
                            pieces.push(link);
                        }
                    }
                }
                let mut objects = Vec::new();
                for (_, grant) in owners {
                    let names = grant.clone();
                    // Different incoming objects share the generic phrase.
                    if !objects.contains(&names) {
                        objects.push(names);
                    }
                }
                let mut held = Vec::new();
                let mut waiting = Vec::new();
                let mut lifetime = false;
                for by in users {
                    let actual = self.needed[&by].supporting(|_, n| n.value) & on == on;
                    lifetime |= !actual;
                    match by {
                        KeptBy::Name(s) => held.push(f.bindings[s].label.clone()),
                        KeptBy::Call(i) if actual => waiting.push(t.labels.calls[&i].clone()),
                        KeptBy::Call(i) => held.push(t.labels.calls[&i].clone()),
                    }
                }
                let how = if !primary {
                    Survival::Reason
                } else if on != crossing {
                    Survival::Possible(f.bindings[slot].label.clone())
                } else {
                    Survival::Certain {
                        owners: objects,
                        used: !lifetime,
                    }
                };
                Word {
                    fact,
                    claim: Claim::Survives { how, held, waiting },
                    pieces,
                }
            })
            .collect()
    }
}
