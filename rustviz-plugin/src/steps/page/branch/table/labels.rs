//! Name the ports already chosen by the delivery relation.
//! Number in written order, including names local to one arm.
use super::super::{describe, Claim, Fact, Fork, Label, ResultColumn, ResultSlot, TestSlot, Word};
use super::*;

#[derive(Default)]
pub(in crate::steps::page) struct Labels {
    pub columns: Vec<ResultColumn>,
    pub places: BTreeMap<(usize, usize), ResultSlot>,
    pub tested: BTreeMap<(usize, usize), TestSlot>,
    // For a last use in an arm we need the visits with a later
    // mention of the name, including visits reading it after a join.
    reads: BTreeMap<Slot, BTreeMap<usize, Ways>>,
    pub products: BTreeMap<Date, usize>,
    pub calls: BTreeMap<usize, String>,
    // Required inputs can vary by arrival even for one call.
    pub inputs: BTreeMap<(usize, usize), Vec<Vec<String>>>,
    pub temporary: Vec<(Site, crate::steps::Kind)>,
    pub constructions: BTreeMap<usize, String>,
    pub temps: BTreeMap<Date, (Slot, Site)>,
}

impl<'h> Table<'h> {
    pub(super) fn fork(&self, at: Date) -> Result<&'h Fork> {
        self.columns[at]
            .visits
            .unanimous(|r, &local| {
                let Local::Split(i) = local else { return None };
                Some(&self.history(r).turns[i].fork)
            })
            .context("two different forks at one split")
    }
}

impl Labels {
    /// A column whose value is first supplied on an arm gets only
    /// a join. Both a waiting assignment and a borrowed temporary
    /// can have that shape.
    pub(super) fn production(&self, index: usize) -> Option<Site> {
        if let Some(p) = self.columns.get(index) {
            Some(p.choice)
        } else {
            self.temporary
                .get(index - self.columns.len())
                .map(|&(site, _)| site)
        }
    }

    pub(super) fn later(&self, slot: Slot, line: usize) -> Ways {
        let Some(uses) = self.reads.get(&slot) else {
            return 0;
        };
        uses.range(line + 1..).fold(0, |all, (_, v)| all | v)
    }

    pub(super) fn slot(&self, port: marks::Port) -> Result<Slot> {
        use marks::Port::*;
        Ok(match port {
            Binding(s) => s,
            Saved(span) => self.places[&(span.0, span.1)].slot,
            Tested(span) => self.tested[&(span.0, span.1)]
                .slot
                .context("unnamed subject")?,
            Temporary(date) => self.temps[&date].0,
            _ => bail!("column on a port without storage"),
        })
    }

    pub(super) fn collect(t: &Table<'_>, file: &File, f: &Function) -> Result<Self> {
        let mut result = Self::default();
        let mut products = BTreeMap::new();
        let mut heads = BTreeMap::new();
        for (d, c) in t.columns.iter().enumerate() {
            // A call or product port in the SVG names a head,
            // never an enclosing expression. Check the inverse of
            // this shorter key before folding ports across visits.
            let head = match c.position.role {
                Operation::Call(s) => Some((history::Op::Call, s)),
                Operation::Build(s) => Some((history::Op::Build, s)),
                _ => None,
            };
            if let Some((op, s)) = head {
                ensure!(
                    *heads.entry((op, s.0)).or_insert(s) == s,
                    "ambiguous port head"
                );
            }
            if let Operation::Build(span) = c.position.role {
                if !t.delivery.fresh.contains_key(&d) {
                    products.insert(span, d);
                }
            }
            for (r, &key) in c.visits.iter() {
                let Local::Event(id) = key else { continue };
                let e = &t.history(r).events[id];
                if let Action::Call { path, ref args, .. } = e.action {
                    result
                        .calls
                        .entry(path.start)
                        .or_insert_with(|| describe::call_name(file, f, t.history(r), path, args));
                }
                if let Action::Read { source, .. }
                | Action::Borrow { source, .. }
                | Action::Mention { source, .. }
                | Action::Load { source, .. }
                | Action::Store { target: source, .. }
                | Action::DropThrough { target: source, .. } = e.action
                {
                    let uses = result.reads.entry(source.slot).or_default();
                    *uses.entry(source.token.first).or_default() |= r.bit();
                }
            }
        }
        for (n, d) in products.into_values().enumerate() {
            result.products.insert(d, n + 1);
            let Operation::Build(at) = t.columns[d].position.role else {
                unreachable!()
            };
            result.constructions.insert(at.0, format!("◇{}", n + 1));
        }
        for (&extent, waiting) in &t.delivery.results {
            let fork = t.fork(t.structure.forks[&extent].split)?;
            let choice = fork.extent;
            let start = choice.start;
            let keyword = if matches!(fork.arms[0].label, Label::Case { .. }) {
                "match"
            } else {
                "if"
            };
            let token = file
                .keyword(start, fork.test.start, keyword)
                .context("missing choice keyword")?;
            let target = waiting.target;
            let mut place = ResultSlot {
                slot: target.slot,
                token,
                keyword,
            };
            let still = waiting.occupied != 0;
            if waiting.alone() {
                let i = result.columns.len();
                let mut label = format!("{} result", place.keyword);
                if i > 0 {
                    label.push_str(&crate::steps::words::number(i + 1));
                }
                place.slot = f.bindings.len() + i;
                let name = f.bindings[target.slot].label.clone();
                let claim = if waiting.through {
                    Claim::StoreColumn {
                        pointer: name,
                        keyword: place.keyword,
                    }
                } else {
                    Claim::ResultColumn {
                        name,
                        keyword: place.keyword,
                        still,
                    }
                };
                let mut heading =
                    Word::new(Fact::ResultColumn(start), claim, target.token).also(place.token);
                if !waiting.through && !still {
                    let mut links = BTreeMap::new();
                    for assignments in waiting.assignments.values() {
                        let token = assignments
                            .unanimous(|r, &k| {
                                let Action::Write { target, .. } = t.history(r).events[k].action
                                else {
                                    return None;
                                };
                                Some(target.token)
                            })
                            .context("different installations inside one choice")?;
                        links.insert(token.bounds(), token);
                    }
                    heading.pieces.extend(links.into_values());
                }
                result.columns.push(ResultColumn {
                    choice,
                    label,
                    heading,
                });
            }
            result.places.insert(choice.bounds(), place);
        }

        let mut number = 0;
        for fork in t.structure.forks.values() {
            let test = t
                .together(fork.split, |_, h, local| {
                    let Local::Split(i) = local else { return None };
                    let history::Input::From(k) = h.turns[i].input else {
                        return Some(None);
                    };
                    let Action::Call {
                        path, ref result, ..
                    } = h.events[k].action
                    else {
                        return Some(None);
                    };
                    Some(
                        result
                            .marked_result()
                            .then_some((path, result.needs_drop())),
                    )
                })
                .context("different tests at one choice")?;
            let Some((path, dropped)) = test else {
                continue;
            };
            let fork = t.fork(fork.split)?;
            let start = fork.extent.start;
            let choice = fork.extent;
            let pattern = match fork.arms[0].label {
                Label::Let { pattern, .. } => Some(pattern),
                _ => None,
            };
            let token = file
                .keyword(
                    start,
                    fork.test.start,
                    if pattern.is_some() { "if" } else { "match" },
                )
                .expect("test keyword");
            let slot = dropped.then_some(f.bindings.len() + result.columns.len());
            let keyword = if pattern.is_some() { "if let" } else { "match" };
            result.tested.insert(
                choice.bounds(),
                TestSlot {
                    slot,
                    keyword,
                    anchor: pattern.unwrap_or(token),
                },
            );
            if !dropped {
                continue;
            }
            number += 1;
            let call = describe::path(file, path, f);
            let mut label = format!("{call} result");
            if number > 1 {
                label.push_str(&crate::steps::words::number(number));
            }
            let heading = Word::new(
                Fact::TestColumn(start),
                Claim::TestColumn { call, keyword },
                path,
            )
            .also(token);
            result.columns.push(ResultColumn {
                choice,
                label,
                heading,
            });
        }

        // A discarded value lives in just the frames which
        // contain its statement. Reserve the same number on all rows.
        let base = f.bindings.len() + result.columns.len();
        let mut owners = f
            .discards
            .iter()
            .filter(|(_, t)| t.needs_drop())
            .map(|(s, k)| ((s.end, s.start), (*s, k.clone())))
            .collect::<BTreeMap<_, _>>();
        let mut issued = BTreeMap::new();
        for (r, a) in t.rows() {
            let h = a.history;
            let statements = h
                .closes
                .iter()
                .flat_map(|c| c.statements.iter().map(|s| s.bounds()))
                .collect::<BTreeSet<_>>();
            let mut discarded = f
                .discards
                .iter()
                .filter(|(s, k)| k.needs_drop() && statements.contains(&s.bounds()));
            for (i, e) in h.events.iter().enumerate() {
                let token = match e.action {
                    Action::Drop {
                        cause: history::Cause::Discard,
                        ..
                    } => discarded.next().context("missing discarded temporary")?.0,
                    Action::Lend { site, value, .. } if !h.private_temporary(value) => {
                        let kind = h.supplied(f, value).context("loan without a temporary")?;
                        let owner = (site, kind.clone());
                        ensure!(
                            *owners
                                .entry((site.end, site.start))
                                .or_insert_with(|| owner.clone())
                                == owner,
                            "ambiguous temporary owner"
                        );
                        site
                    }
                    _ => continue,
                };
                if i >= a.first {
                    let at = t.date(r, Local::Event(i))?;
                    ensure!(
                        *issued.entry(at).or_insert(token) == token,
                        "different temporary owners"
                    );
                }
            }
            ensure!(discarded.next().is_none(), "unpaid temporary");
        }
        result.temporary = owners.into_values().collect();
        for (at, site) in issued {
            let i = result
                .temporary
                .binary_search_by_key(&(site.end, site.start), |(s, _)| (s.end, s.start))
                .expect("known owner");
            result.temps.insert(at, (base + i, site));
        }
        // The last consumer may owe the loan of an earlier
        // anonymous input. Name it only after numbering every site.
        for (r, a) in t.rows() {
            let h = t.history(r);
            for &id in h.shared.results.keys().filter(|&&k| k >= a.first) {
                let Action::Call { path, .. } = h.events[id].action else {
                    bail!("no result")
                };
                let sets = result.inputs.entry(path.bounds()).or_default();
                let owners = describe::result_owners(f, h, id, &result.temporary);
                if !sets.contains(&owners) {
                    sets.push(owners);
                }
            }
        }
        Ok(result)
    }
}
