//! Independent order for simultaneous ends. The address of an
//! issue in the union is the least path from any root. A complete
//! path sorts after every proper continuation of itself.
use super::*;

type Issue = (usize, usize);

fn occurrence(h: &Facts<'_>, k: Id) -> Result<Issue> {
    if let Action::Lend { site, .. } = h.events[k].action {
        return Ok(site.bounds());
    }
    let Action::Borrow { source, .. } = h.events[k].action else {
        bail!("no public issue")
    };
    Ok(source.token.bounds())
}

impl Contract {
    fn end_order(visits: &[Facts<'_>]) -> Result<BTreeMap<Issue, usize>> {
        let mut levels = BTreeMap::<Issue, usize>::new();
        let mut earlier = BTreeMap::<Issue, BTreeSet<Issue>>::new();
        for h in visits {
            let mut chain = BTreeSet::new();
            for (i, e) in h.events.iter().enumerate() {
                if !matches!(e.action, Action::Borrow { .. }) && !h.shared.loans.contains_key(&i) {
                    continue;
                }
                let at = occurrence(h, i)?;
                let loan = h.shared.loans.get(&i).context("borrow without loan")?;
                // A formatting address must be released before each
                // outstanding head of the value being printed.
                let supplied = h
                    .shared
                    .arguments
                    .get(&i)
                    .into_iter()
                    .flat_map(|w| w.issues.iter().copied().skip(1));
                for k in supplied.chain(loan.parents.iter().copied()) {
                    ensure!(k < i, "parent not yet issued");
                    earlier.entry(at).or_default().insert(occurrence(h, k)?);
                }
                let d = levels.entry(at).or_default();
                *d = (*d).max(chain.len());
                ensure!(chain.insert(at), "two loan issues at one borrowing use");
            }
            ensure!(chain.len() == h.shared.loans.len(), "incomplete issue list");
        }
        let mut order = levels.iter().map(|(&k, &n)| (n, k)).collect::<Vec<_>>();
        order.sort_unstable();
        let mut paths = BTreeMap::<Issue, Vec<usize>>::new();
        for (rank, (_, k)) in order.into_iter().enumerate() {
            let mut path = Vec::new();
            for predecessor in earlier.remove(&k).unwrap_or_default() {
                let candidate = paths.get(&predecessor).context("unordered loan families")?;
                if path.is_empty() || candidate < &path {
                    path.clone_from(candidate);
                }
            }
            // Both the earlier comparison and the final sort put
            // the sentinel above every later issue.
            path.pop();
            path.extend([rank, usize::MAX]);
            paths.insert(k, path);
        }
        let mut ranked = paths.into_iter().map(|(s, p)| (p, s)).collect::<Vec<_>>();
        ranked.sort_unstable();
        Ok(ranked
            .into_iter()
            .enumerate()
            .map(|(i, (_, s))| (s, i))
            .collect())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Point {
    Arm(usize, usize, usize),
    Read(usize, usize),
    Load(usize, usize),
    Write(usize, usize),
    Store(usize, usize),
    Drop(usize, usize),
    Mention(usize, usize),
    Call(usize, usize),
    Part(usize, usize),
    Copy(usize, usize),
    Test(usize, usize),
    Inspect(Slot),
    Retire(Slot),
}

impl Point {
    fn op(h: &Facts<'_>, a: &Action) -> Option<Self> {
        use Action::*;
        let at =
            |p: &written::Place, kind: fn(usize, usize) -> Point| kind(p.token.start, p.token.end);
        Some(match a {
            Read { source, .. } => at(source, Self::Read),
            Load { source, .. } => at(source, Self::Load),
            Write { target, .. } => at(target, Self::Write),
            Store { target, .. } => at(target, Self::Store),
            DropThrough { target, .. } => at(target, Self::Drop),
            Mention { source, .. } => at(source, Self::Mention),
            Inspect { slot, .. } => Self::Inspect(*slot),
            Retire { slot } => Self::Retire(*slot),
            Build { shape, .. } => Self::Part(shape.head.start, shape.head.end),
            Compute {
                site,
                operator: history::Operator::CopyElement,
                ..
            } => Self::Copy(site.start, site.end),
            InspectResult { call } => {
                let Call { path, .. } = h.events[*call].action else {
                    return None;
                };
                Self::Test(path.start, path.end)
            }
            Complete { call } => {
                let Call { path, .. } = h.events[*call].action else {
                    return None;
                };
                Self::Call(path.start, path.end)
            }
            _ => return None,
        })
    }

    fn of(h: &Facts<'_>, end: &history::LoanEnd) -> Result<Self> {
        match end.point {
            history::End::Use(u) => {
                Self::op(h, &h.events[u.after].action).context("unidentified completion")
            }
            history::End::Entry { turn, .. } => {
                let t = &h.turns[turn];
                Ok(Self::Arm(t.fork.extent.start, t.fork.extent.end, t.arm))
            }
        }
    }
}

// Also used when a statement about what remains borrowed must
// hold on arrivals without this payment.
pub(in crate::steps::audit) fn corresponding(
    v: &Facts<'_>,
    e: &history::LoanEnd,
    w: &Facts<'_>,
) -> Result<(Id, usize)> {
    let at = Point::of(v, e)?;
    if let Point::Arm(start, end, arm) = at {
        let turn = w
            .turns
            .iter()
            .find(|t| t.fork.extent.start == start && t.fork.extent.end == end && t.arm == arm)
            .context("no corresponding entrance")?;
        return Ok((turn.start, turn.fork.test.end));
    }
    let mut positions = w
        .events
        .iter()
        .enumerate()
        .filter(|(_, e)| Point::op(w, &e.action) == Some(at));
    let (id, _) = positions.next().context("no corresponding use")?;
    ensure!(positions.next().is_none(), "several occurrences of one use");
    Ok((id, usize::MAX))
}

type Account = (bool, usize, usize);
struct Charge {
    visit: usize,
    end: Id,
    site: Issue,
    owner: Account,
    access: history::Access,
    // Tie by the name for a named end and by the argument
    // position for a direct borrow. Other senders use zero.
    sender: (u8, usize),
    parents: BTreeSet<Issue>,
}

impl Charge {
    fn new(v: usize, h: &Facts<'_>, end: Id, due: &BTreeMap<Id, Id>) -> Result<Self> {
        let e = &h.shared.ends[end];
        let k = e.issue;
        let (owner, access) = match h.events[k].action {
            Action::Lend { site, access, .. } => ((true, site.start, site.end), access),
            Action::Borrow { source, access, .. } => ((false, source.slot, 0), access),
            _ => bail!("no issue for a release"),
        };
        // Read each complete supplier path from the operand.
        // A formatter also borrows the pointer being printed.
        let heads = h
            .shared
            .arguments
            .get(&k)
            .map_or(std::slice::from_ref(&k), |a| a.issues.as_slice());
        ensure!(heads.first() == Some(&k), "wrong operand at release");
        let mut parents = BTreeSet::new();
        for head in heads {
            for &p in h.paths[head].iter().filter(|&&j| {
                j != k
                    && due
                        .get(&j)
                        .is_some_and(|&i| completion(h, &h.shared.ends[i]) == completion(h, e))
            }) {
                parents.insert(occurrence(h, p)?);
            }
        }
        // Keep a direct argument, a possible dot-only payment,
        // a return from a call and a named transfer distinct.
        let sender = match &e.point {
            history::End::Entry { departed, .. } => {
                (0, departed.first().context("no departing name")?.slot)
            }
            history::End::Use(u) => match u.by {
                Holder::Named { slot, .. }
                | Holder::Lifetime {
                    slot,
                    argument: None,
                    ..
                } => (0, slot),
                Holder::Argument { operand, call } if operand == k => {
                    (3, Contract::input_number(h, call, k)?)
                }
                Holder::Argument { .. }
                | Holder::Lifetime {
                    argument: Some(_), ..
                } => (1, 0),
                _ => (2, 0),
            },
        };
        Ok(Self {
            visit: v,
            end,
            site: occurrence(h, k)?,
            owner,
            access,
            sender,
            parents,
        })
    }
}

// For one operation compare the sets of actual issues for each
// owner. Different issue sets call for a common display order.
// Propagate each dependent name back to its prerequisites. A
// proper inclusion strictly orders the two ends. In the case of
// equality carry the distance along the *actual* issuing sites.
fn levels(
    charges: &[Charge],
    rank: &BTreeMap<Issue, usize>,
) -> Result<BTreeMap<Issue, (usize, usize)>> {
    let mut seen = BTreeMap::<Account, BTreeMap<usize, Vec<Issue>>>::new();
    let mut owners = BTreeMap::new();
    let mut parents = BTreeMap::<Issue, BTreeSet<Issue>>::new();
    for c in charges {
        seen.entry(c.owner)
            .or_default()
            .entry(c.visit)
            .or_default()
            .push(c.site);
        ensure!(
            owners.insert(c.site, c.owner).is_none_or(|s| s == c.owner),
            "different owners at one issue"
        );
        for &p in &c.parents {
            ensure!(
                rank[&c.site] < rank[&p],
                "simultaneous parent before its child"
            );
            parents.entry(c.site).or_default().insert(p);
        }
    }
    // The local lists arrive in issue order. Compare actual sets
    // even when the histories numbered two suppliers differently.
    let same = seen.values_mut().all(|by_visit| {
        for sites in by_visit.values_mut() {
            sites.sort_unstable();
        }
        let mut all = by_visit.values();
        let first = all.next().unwrap();
        all.all(|s| s == first)
    });
    if same {
        return Ok(owners.keys().map(|&s| (s, (rank[&s], 0))).collect());
    }
    let mut up = BTreeMap::<Account, BTreeSet<Account>>::new();
    for (site, ps) in &parents {
        for p in ps {
            up.entry(owners[site]).or_default().insert(owners[p]);
        }
    }
    let mut counts = BTreeMap::<Account, usize>::new();
    for &x in seen.keys() {
        let mut work = BTreeSet::from([x]);
        let mut visited = BTreeSet::new();
        while let Some(s) = work.pop_first() {
            if visited.insert(s) {
                *counts.entry(s).or_default() += 1;
                work.extend(up.get(&s).into_iter().flatten().copied());
            }
        }
    }
    let mut ordered = owners.keys().copied().collect::<Vec<_>>();
    ordered.sort_unstable_by_key(|t| rank[t]);
    let mut levels: BTreeMap<_, _> = owners.iter().map(|(&k, s)| (k, (counts[s], 0))).collect();
    for k in ordered {
        let (n, height) = levels[&k];
        for p in parents.get(&k).into_iter().flatten() {
            let (m, h) = levels.get_mut(p).context("unpaid ancestor")?;
            ensure!(*m >= n, "lost dependent");
            if *m == n {
                *h = (*h).max(height + 1);
            }
        }
    }
    Ok(levels)
}

impl Contract {
    pub(in crate::steps::audit) fn order_releases(
        visits: &[Facts<'_>],
        contracts: &mut [Self],
    ) -> Result<()> {
        let rank = Self::end_order(visits)?;
        let mut dates = BTreeMap::<Point, Vec<Charge>>::new();
        ensure!(
            contracts.len() == visits.len(),
            "wrong number of payment schedules"
        );
        for (i, (h, c)) in visits.iter().zip(&mut *contracts).enumerate() {
            let ends = &h.shared.ends;
            ensure!(
                ends.windows(2).all(|pair| {
                    let key = |i: usize| (completion(h, &pair[i]), pair[i].issue);
                    key(0) < key(1)
                }),
                "wrong order of loan ends"
            );
            let due: BTreeMap<_, _> = ends.iter().enumerate().map(|(k, e)| (e.issue, k)).collect();
            ensure!(
                due.len() == ends.len()
                    && h.shared.loans.keys().all(|&k| match due.get(&k) {
                        None => h.shared.returned.contains(&k),
                        Some(&id) =>
                            h.shared.returned.contains(&k)
                                == (ends[id].requirement() == history::Requirement::Caller),
                    }),
                "incomplete repayment"
            );
            for (k, e) in ends.iter().enumerate() {
                dates
                    .entry(Point::of(h, e)?)
                    .or_default()
                    .push(Charge::new(i, h, k, &due)?);
            }
            c.release_class.resize(ends.len(), (0, 0, 0));
        }
        for (date, mut list) in dates.into_values().enumerate() {
            let layer = levels(&list, &rank)?;
            let key = |c: &Charge| (layer[&c.site], c.owner, c.access, c.sender);
            list.sort_by_key(|c| (key(c), c.visit, rank[&c.site]));
            for (class, group) in list.chunk_by(|x, y| key(x) == key(y)).enumerate() {
                for run in group.chunk_by(|x, y| x.visit == y.visit) {
                    for (n, c) in run.iter().enumerate() {
                        contracts[c.visit].release_class[c.end] = (date, class, n);
                    }
                }
            }
        }
        for (h, c) in visits.iter().zip(contracts) {
            let mut ids: Vec<_> = (0..h.shared.ends.len()).collect();
            ids.sort_by_key(|&k| (completion(h, &h.shared.ends[k]), c.release_class[k]));
            c.release_rank.resize(ids.len(), 0);
            for (i, id) in ids.into_iter().enumerate() {
                c.release_rank[id] = i;
            }
        }
        Ok(())
    }
}
