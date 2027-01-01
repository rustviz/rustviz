//! Every visit contributes a premise. An address is determinate
//! only when every usable instance has the same referent. A single
//! counterexample suffices to refuse an edit. Group the reasons for
//! that refusal independently of the contents of a particular slot.
use super::*;
use crate::steps::words::{
    Across, Borrowing, Change, Keeper, KeptBy, Need, Obstruction, Restriction,
};

// A read can be the first conflict for p on just one visit and
// nevertheless take place on *all* the visits reaching the break.
#[derive(Default)]
pub(super) struct Accesses(BTreeMap<(usize, usize), Ways>);

#[derive(Default)]
struct Addresses {
    targets: Vec<Referent>,
    origins: Vec<Site>,
    sources: BTreeMap<usize, Site>,
}

impl Addresses {
    fn observe(&mut self, f: &Function, h: &History, receipt: Id) {
        use history::Origin;
        let r = &h.shared.references[&receipt];
        if let Origin::Issue(k) = r.origin {
            let Action::Borrow { source, .. } = h.events[k].action else {
                unreachable!()
            };
            self.sources.insert(source.token.start, source.token);
        }
        let name = if r.origin == Origin::Literal {
            Referent::Literal
        } else {
            let owner = &f.bindings[h.shared.referent(receipt).expect("address")];
            if !self.origins.contains(&owner.token) {
                self.origins.push(owner.token);
            }
            describe::referent(owner)
        };
        if !self.targets.contains(&name) {
            self.targets.push(name);
        }
    }
}

#[derive(Default)]
struct Open {
    names: BTreeMap<(Borrowing, KeptBy, bool), (Ways, Keeper)>,
    several: bool,
    dates: BTreeSet<usize>,
    sites: BTreeMap<usize, Site>,
    count: usize,
}

impl Open {
    fn add(&mut self, bit: Ways, restrictions: &[Restriction], several: bool, until: &[usize]) {
        self.several |= several;
        self.count += 1;
        self.dates.extend(until);
        for r in restrictions {
            for k in &r.holders {
                let claim = self
                    .names
                    .entry((r.access, k.by, k.need == Need::Input))
                    .or_insert_with(|| (0, k.clone()));
                claim.0 |= bit;
                claim.1.need = claim.1.need.max(k.need);
            }
        }
    }

    // Only identical sets can justify "and". Two possible
    // keepers may even belong to mutually exclusive arms.
    fn clauses(&self, ways: Ways) -> Vec<Restriction> {
        let mut positions = BTreeMap::new();
        let mut clauses = Vec::<Restriction>::new();
        for (&(access, ..), &(support, ref keeper)) in &self.names {
            let i = *positions.entry((access, support)).or_insert_with(|| {
                let n = clauses.len();
                clauses.push(Restriction {
                    access,
                    holders: vec![],
                    possible: support != ways,
                });
                n
            });
            clauses[i].holders.push(keeper.clone());
        }
        clauses
    }
}

struct Loss<'a> {
    owner: &'a str,
    through: bool,
    why: &'a Change,
    line: usize,
    links: [Site; 3],
    bit: Ways,
}

impl Accesses {
    pub(super) fn new(visits: &[Visit<'_>]) -> Self {
        let mut all = Self::default();
        use Action::*;
        for v in visits {
            let mut add = |s: Site| *all.0.entry((s.start, s.end)).or_default() |= v.bit;
            for e in &v.h.events {
                match e.action {
                    Read { source, .. }
                    | Borrow { source, .. }
                    | Load { source, .. }
                    | Store { target: source, .. }
                    | Write { target: source, .. } => add(source.token),
                    Call { path, .. } => add(path),
                    _ => {}
                }
            }
            for c in &v.h.closes {
                add(Site {
                    first: c.block.last,
                    start: c.block.end - 1,
                    ..c.block
                })
            }
        }
        all
    }

    fn reasons(&self, ways: Ways, losses: Vec<Loss<'_>>) -> Vec<Obstruction> {
        let mut list = Vec::<(Obstruction, Ways, bool)>::new();
        for l in losses {
            let site = l.links[2];
            let certain = self.0[&(site.start, site.end)] & ways == ways;
            let cause = l.why.phrase_key();
            let pos = list.iter().position(|(o, _, fixed)| {
                o.owner == l.owner
                    && o.through == l.through
                    && *fixed == certain
                    && (!certain || (o.causes[0].0 == *cause && o.causes[0].1[0] == l.line))
            });
            if let Some(pos) = pos {
                let (g, support, _) = &mut list[pos];
                *support |= l.bit;
                if let Some((_, rows)) = g.causes.iter_mut().find(|(c, _)| c == cause) {
                    rows.push(l.line);
                } else {
                    g.causes.push((cause.clone(), vec![l.line]));
                }
            } else {
                list.push((
                    Obstruction {
                        owner: l.owner.into(),
                        through: l.through,
                        possible: false,
                        causes: vec![(cause.clone(), vec![l.line])],
                    },
                    l.bit,
                    certain,
                ))
            }
        }
        let mut reasons: Vec<_> = list
            .into_iter()
            .map(|(mut o, w, fixed)| {
                o.possible = !fixed && w != ways;
                for (_, lines) in &mut o.causes {
                    lines.sort_unstable();
                    lines.dedup();
                }
                o.causes.sort_by_key(|(_, rows)| rows[0]);
                o
            })
            .collect();
        // Put the subjects of each conjunction in written order.
        // Keep separate sentences in first-witness order. A change
        // inside an initializer can precede delivery to an earlier row.
        for group in reasons.split_mut(|o| o.possible) {
            group.sort_by_key(|o| o.causes[0].1[0]);
        }
        reasons
    }

    pub(super) fn answer(
        &self,
        file: &File,
        f: &Function,
        histories: &[&History],
        s: Slot,
        entries: Vec<(usize, Interval)>,
    ) -> Interval {
        let b = &f.bindings[s];
        let first = &entries[0].1;
        let Claim::AtBreak(_, rights) = first.word.claim else {
            unreachable!()
        };
        let mut joint = Across {
            name: b.label.clone(),
            ..Across::default()
        };
        let mut word = first.word.clone();
        word.fact = Fact::Gap(first.first, s);
        let mut ways = 0;
        let mut states = States::default();
        let mut open = Open::default();
        let mut losses = vec![];
        let mut addresses = Addresses::default();
        let mut hidden = None;
        let mut same = true;
        let mut brush = first.brush;
        let mut actual = first.actual;
        let mut extension = None;
        for (v, i) in &entries {
            let h = histories[*v];
            let bit = 1u64 << v;
            ways |= bit;
            brush = brush.meet(i.brush);
            if let Some(x) = &mut actual {
                *x = x.meet(i.actual.unwrap());
            }
            let Fact::Gap(k, _) = i.word.fact else {
                unreachable!()
            };
            let gap = &h.gaps[k];
            let a = &gap.slots[gap.active.binary_search(&s).unwrap()];
            hidden = a.hidden_by;
            extension = a.interference.as_deref();
            states.add(h, a.state);
            if let State::Full(r) = a.state {
                if b.ty.is_reference() && hidden.is_none() && a.invalid.is_none() {
                    addresses.observe(f, h, r);
                }
            }
            let Claim::AtBreak(reason, _) = &i.word.claim else {
                unreachable!()
            };
            match reason {
                Line::Invalid {
                    through,
                    owner,
                    cause,
                    line,
                    ..
                } => losses.push(Loss {
                    owner,
                    through: *through,
                    why: cause,
                    line: *line,
                    bit,
                    links: i.word.pieces[1 + usize::from(hidden.is_some())..]
                        .try_into()
                        .expect("owner, issue and conflict"),
                }),
                Line::Borrowed {
                    restrictions,
                    several,
                    until,
                    ..
                } => {
                    open.add(bit, restrictions, *several, until);
                    for d in &a.demands {
                        let Action::Borrow { source, .. } = h.events[d.issue].action else {
                            unreachable!()
                        };
                        open.sites.insert(source.token.start, source.token);
                    }
                    // A uniform reason needs only the distinct dates.
                    let mut base = word.claim.clone();
                    if let Claim::AtBreak(Line::Borrowed { until: dates, .. }, _) = &mut base {
                        dates.clone_from(until);
                    }
                    same &= base == i.word.claim;
                }
                _ => same &= i.word.claim == word.claim,
            }
            for &site in &i.word.pieces {
                word = word.also(site);
            }
        }
        let name = &b.label;
        let joined = |form| {
            Claim::AtBreak(
                Line::Joined(
                    form,
                    hidden.map(|v| (b.spelling.clone(), f.bindings[v].label.clone())),
                ),
                rights,
            )
        };
        let n = entries.len();
        if !states.empty && states.losses.is_empty() && losses.is_empty() && hidden.is_none() {
            if addresses.targets.len() > 1 {
                joint.targets = addresses.targets;
                for s in addresses.origins {
                    word = word.also(s);
                }
            }
            if addresses.sources.len() > 1 {
                for &s in addresses.sources.values() {
                    word = word.also(s);
                }
            }
        }
        let dates = states.dates();
        let available = states.losses.is_empty() && !states.empty;
        let general = !losses.is_empty()
            || !joint.targets.is_empty()
            || extension.is_some()
            || (open.count > 0 && !same);
        if general {
            joint.empty = states.empty;
            joint.moves = dates;
            if !losses.is_empty() {
                // Give each distinct first obstruction all three of its
                // links, even when neighbouring triples share a token.
                // A healthy arrival's address isn't part of this claim.
                word.pieces = word.pieces[..1 + usize::from(hidden.is_some())].to_vec();
                let mut seen = BTreeSet::new();
                for loss in &losses {
                    if seen.insert((loss.links[1].start, loss.links[2].start)) {
                        word.pieces.extend(loss.links);
                    }
                }
                for (_, i) in &entries {
                    if matches!(i.word.claim, Claim::AtBreak(Line::Borrowed { .. }, _)) {
                        for &site in &i.word.pieces {
                            word = word.also(site);
                        }
                    }
                }
                joint.obstacles = self.reasons(ways, losses);
            }
            joint.restrictions = open.clauses(ways);
            joint.until = open.dates.into_iter().collect();
            joint.several = open.several;
            for &site in open.sites.values() {
                word = word.also(site);
            }
            if let Some(x) = extension {
                let mut links = vec![];
                joint.extension = Some(describe::loss::extension(
                    file,
                    f,
                    histories[x.visit],
                    x,
                    &mut links,
                ));
                // A hypothetical conflict also identifies its issue.
                // A self-conflict just needs the owner and issue.
                let rest = word.pieces.split_off(1);
                word.pieces.extend(links);
                for site in rest {
                    word = word.also(site);
                }
            }
            joint.opposite = n == 2
                && !joint.moves.is_empty()
                && open.count == 1
                && !joint.several
                && matches!(joint.restrictions.as_slice(), [r] if r.access.direct_shared()
                    && matches!(r.holders.as_slice(),[k] if k.need<Need::Lifetime));
            word.claim = joined(Join::Across(Box::new(joint)));
        } else if let Claim::AtBreak(Line::Borrowed { until, .. }, _) = &mut word.claim {
            *until = open.dates.into_iter().collect();
        } else if !available {
            let claim = if !dates.is_empty() {
                joined(Join::Unavailable {
                    name: name.clone(),
                    lines: dates,
                    possible: states.full,
                    empty: states.empty,
                })
            } else if states.full {
                joined(Join::MaybeEmpty(name.clone()))
            } else {
                word.claim
            };
            word = Word::new(word.fact, claim, b.token);
            if let Some(v) = hidden {
                word = word.also(f.bindings[v].token);
            }
        }
        for &s in states.losses.values() {
            word = word.also(s);
        }
        Interval {
            inline: first.inline,
            first: first.first,
            last: first.last,
            word,
            brush,
            actual,
        }
    }
}
