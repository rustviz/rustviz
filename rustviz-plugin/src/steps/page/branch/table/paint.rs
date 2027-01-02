//! Assemble levels by key. The local descriptions supply wording,
//! links and colours. Neither their list order nor equality of
//! sentences determines what is present at a position.
use super::super::{describe, entrance, port, project, Arm, Branches, Stage, Trail, Walk};
use super::*;
use crate::steps::page::model::*;
use crate::steps::words::{Claim, EndCause, Exit};
use marks::Port as Endpoint;
use schedule::Level;
use stops::Stop::{self, *};

mod collect;
mod common;
mod products;
mod release;

#[derive(Default)]
struct Drafts {
    points: BTreeMap<Stop, On<Moment>>,
    products: BTreeMap<Stop, BTreeMap<Slot, On<Option<Brush>>>>,
    breaks: BTreeMap<(Date, Slot), On<Interval>>,
}

struct Page<'t, 'h> {
    f: &'t Function,
    table: &'t Table<'h>,
    drafts: Drafts,
    code: BTreeSet<(usize, Ways)>,
    drops: BTreeMap<(Slot, Fact, Ways), Ways>,
    legs: BTreeMap<Ways, Arm>,
    // Before the next level, one current stroke per arrival.
    strokes: Vec<Vec<Option<Brush>>>,
}

impl Table<'_> {
    pub(in crate::steps::page) fn paint(
        &self,
        file: &File,
        owner: u32,
        heading: Site,
        f: &Function,
    ) -> Result<Body> {
        let mut common: Option<Body> = None;
        let mut request = None;
        let mut tokens = BTreeMap::new();
        let mut calls = BTreeMap::new();
        let mut prefixes = BTreeMap::new();
        let mut walks = vec![];
        let mut changing = vec![];
        let mut drafts = Drafts::default();
        for (r, a) in self.rows() {
            let h = a.history;
            let mut b = describe::body(file, owner, heading, f, self.view(r.0));
            if common.is_none() {
                request = project::Request::new(file, f, &b);
                changing.resize_with(b.columns.len(), BTreeMap::new);
            }
            ensure!(
                changing.len() == b.columns.len(),
                "different sets of columns"
            );
            if let Some(q) = &mut request {
                q.observe(h, &b);
            }
            for (calendar, col) in changing.iter_mut().zip(&b.columns) {
                for &dates in &col.unsettled {
                    *calendar.entry(dates).or_insert(0) |= r.bit();
                }
            }
            for (site, p) in b.tokens.drain(..) {
                let token = (site, port(h, p));
                ensure!(
                    *tokens.entry((site.start, site.end)).or_insert(token) == token,
                    "two names on one token"
                );
            }
            for (_, pair) in std::mem::take(&mut b.calls) {
                calls.insert(pair.1.start, pair);
            }
            for (token, steps) in std::mem::take(&mut b.prefixes) {
                ensure!(
                    *prefixes.entry(token).or_insert_with(|| steps.clone()) == steps,
                    "different paths to one selector"
                );
            }
            walks.push(Walk::read(&mut b));
            drafts.add(self, r, &mut b)?;
            common.get_or_insert(b);
        }
        let mut b = common.context("no arrivals")?;
        let mut page = Page {
            f,
            table: self,
            strokes: vec![vec![None; b.columns.len()]; walks.len()],
            drafts,
            code: BTreeSet::new(),
            drops: BTreeMap::new(),
            legs: BTreeMap::new(),
        };
        let all = self.rows().fold(0, |v, (r, _)| v | r.bit());
        let mut root = page.trail(&self.structure.main, all, file)?;
        root.control(b.columns.len(), false);
        ensure!(
            page.drafts.points.is_empty(),
            "extra marks after the last position"
        );
        ensure!(
            page.strokes.iter().flatten().all(Option::is_none),
            "unclosed stroke"
        );
        ensure!(page.drafts.products.is_empty(), "unpaid changes to fields");
        b.prefixes = prefixes;
        b.tokens = tokens
            .into_values()
            .filter(|(_, p)| !matches!(p,Port::Column(s) if f.bindings.get(*s).is_some_and(|b|b.subject.is_some())))
            .collect();
        b.calls = calls;
        b.intervals.resize_with(b.columns.len(), Vec::new);
        let mut gaps = BTreeMap::new();
        for (key, q) in &self.questions.0 {
            let &(d, s) = key;
            let items = page.drafts.breaks.remove(key).context("missing question")?;
            let i = self.answer(file, f, d, s, q, &items)?;
            let domain = gaps.entry(i.key()).or_insert(q.answers.ways);
            ensure!(
                *domain == q.answers.ways,
                "different domains at one question"
            );
            b.intervals[s].push(i);
        }
        ensure!(page.drafts.breaks.is_empty(), "extra question");
        b.branches = Some(Branches {
            walks,
            root,
            changing,
            code: page.code,
            drops: page.drops,
            gaps,
            legs: page.legs,
        });
        if let Some(request) = request {
            request.apply(&mut b);
        }
        Ok(b)
    }
}

impl Page<'_, '_> {
    // A word of another arm may share the last row of this
    // body. Count it even if this arm occupies the row start.
    fn body_rows(&mut self, file: &File, arm: &history::Arm, ways: Ways) {
        use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
        let pattern = match arm.label {
            history::Label::Case { pattern, .. } => Some(pattern),
            _ => None,
        };
        for site in pattern.into_iter().chain(arm.body) {
            let mut row = site.first;
            let mut at = site.start;
            for token in tokenize(file.snippet(site), FrontmatterAllowed::No) {
                let end = at + token.len as usize;
                let word = &file.text[at..end];
                if matches!(token.kind, K::Ident | K::RawIdent | K::Literal { .. })
                    && word != "else"
                {
                    self.code.insert((row, ways));
                }
                row += word.matches('\n').count();
                at = end;
            }
        }
    }

    fn trail(&mut self, dates: &[Date], ways: Ways, file: &File) -> Result<Trail> {
        let f = self.f;
        let t = self.table;
        let mut out = Trail {
            ways,
            ..Trail::default()
        };
        for &at in dates {
            ensure!(t.crossing(at) == ways, "broken arm domain");
            match t.columns[at].position.role {
                Operation::Question(_) => {
                    let (row, byte) = t
                        .together(at, |_, h, x| {
                            let Local::Question(i) = x else { return None };
                            Some((h.gaps[i].first, h.gaps[i].inline))
                        })
                        .context("two locations of the same break")?;
                    if let Some(byte) = byte {
                        out.stages.push(Stage::Edit { row, byte });
                    }
                }
                Operation::Split(span) => {
                    let fork = t.fork(at)?.clone();
                    let mut arms = vec![];
                    let mut split = BTreeSet::new();
                    for (i, &start) in t.structure.forks[&span].entrances.iter().enumerate() {
                        let arm =
                            self.trail(&t.structure.arms[&(span, i)], t.crossing(start), file)?;
                        self.body_rows(file, &fork.arms[i], arm.ways);
                        let (ordinary, token) = entrance(file, &fork, i);
                        let claim = t
                            .together(start, |_, h, x| {
                                use history::Probe::*;
                                let Local::Entrance(n) = x else { return None };
                                let Some(trial) = &h.turns[n].trial else {
                                    return Some(ordinary.clone());
                                };
                                Some(match trial.tests.as_slice() {
                                    [.., Low(a), High(b)] if *a == i && *b == i => {
                                        Claim::BothBounds(match ordinary {
                                            Claim::Arm(j) => Some(j),
                                            Claim::Then => None,
                                            _ => return None,
                                        })
                                    }
                                    [.., Keys(group)] if group.len() > 1 && group.contains(&i) => {
                                        Claim::JointTest(
                                            i + 1,
                                            group.iter().map(|j| j + 1).collect(),
                                        )
                                    }
                                    _ => ordinary.clone(),
                                })
                            })
                            .context("different tests for one leg")?;
                        self.legs.insert(
                            arm.ways,
                            Arm {
                                word: Word::new(Fact::Way(fork.test.start, i), claim, token),
                                body: fork.arms[i].body,
                            },
                        );
                        for (&s, &width) in &arm.widths {
                            let before = if let Some(b) = f.bindings.get(t.groups.place(s).slot) {
                                b.token.start < fork.extent.start || b.subject == Some(fork.test)
                            } else {
                                // A discarded result is received after its
                                // operands, and ends in the same statement.
                                // Only saved or tested results can span a fork.
                                t.labels
                                    .columns
                                    .get(s - t.groups.named())
                                    .is_some_and(|p| p.choice.start <= fork.extent.start)
                            };
                            if before {
                                split.insert(s);
                            } else {
                                out.widths.insert(s, width);
                            }
                        }
                        arms.push(arm);
                    }
                    for &slot in &split {
                        let sum = arms
                            .iter()
                            .map(|a| a.widths.get(&slot).copied().unwrap_or(1))
                            .sum();
                        let width = out.widths.entry(slot).or_default();
                        *width = (*width).max(sum);
                    }
                    out.stages.push(Stage::Split {
                        spent: t.labels.spent.get(&fork.test.start).map(|&s| {
                            (
                                s,
                                match f.bindings.get(s) {
                                    Some(b) if b.mutable => Brush::Full,
                                    Some(_) => Brush::Double,
                                    None => Brush::Waiting,
                                },
                            )
                        }),
                        fork,
                        slots: split.into_iter().collect(),
                        arms,
                    });
                }
                _ => {}
            }
            for level in t.schedule.at.get(&at).into_iter().flatten() {
                for &p in level.columns.keys() {
                    out.widths.entry(t.labels.slot(p)?).or_insert(1);
                }
                let stage = self.level(level, ways)?;
                if let Stage::Point(_, _, cuts) = &stage {
                    for &s in cuts.keys() {
                        out.widths.entry(s).or_insert(1);
                    }
                }
                out.stages.push(stage);
            }
        }
        Ok(out)
    }
}

// An absent payment has no effect. A loss is paid before a
// possible replacement at this stop. A direct loan has its
// final brush on the last affected dot. The layout preserves
// the intervening double line up to the restoration contact.
struct Transition {
    cuts: BTreeMap<Slot, Option<Brush>>,
    after: BTreeMap<Slot, Option<Brush>>,
}

impl Page<'_, '_> {
    fn cross(
        &mut self,
        level: &Level,
        ways: Ways,
        dots: &BTreeMap<Slot, On<Dot>>,
    ) -> Result<Transition> {
        let mut result = Transition {
            cuts: BTreeMap::new(),
            after: BTreeMap::new(),
        };
        let changes = self
            .drafts
            .products
            .remove(&level.anchor)
            .unwrap_or_default();
        let mut accounts = BTreeMap::new();
        for (&p, c) in &level.columns {
            let s = self.table.labels.slot(p)?;
            ensure!(
                accounts.insert(s, schedule::Contact { ..*c }).is_none(),
                "two ports on one column"
            );
        }
        // A member can change without an operation of its own.
        // Charge that transition only on visits actually affected.
        for (&s, visits) in &changes {
            accounts.entry(s).or_default().restored |= visits.ways;
        }
        for (slot, c) in accounts {
            let local = dots.get(&slot);
            ensure!(
                local.map_or(0, |d| d.ways) == c.dots,
                "wrong dot support at {:?} column {slot}",
                level.anchor
            );
            let before = |r: Row| self.strokes[r.0][slot];
            let outgoing = c.outgoing(ways, before, |r| {
                if let Some(&paint) = changes.get(&slot).and_then(|a| a.get(r)) {
                    return Ok(paint);
                }
                if let Some(d) = local.and_then(|o| o.get(r)) {
                    return Ok(d.after);
                }
                ensure!(before(r).is_some(), "change to an absent column");
                Ok(if c.lost & r.bit() != 0 {
                    Some(Brush::Missing)
                } else {
                    before(r)
                })
            })?;
            for (r, &b) in outgoing.iter() {
                self.strokes[r.0][slot] = b;
            }
            if c.dots != 0 || c.lost != 0 || changes.contains_key(&slot) {
                ensure!(
                    outgoing.unanimous(|_, b| Some(b.is_some())).is_some(),
                    "unequal scopes at a contact"
                );
                let brush = outgoing.iter().filter_map(|(_, b)| *b).reduce(Brush::meet);
                if c.dots != 0 {
                    result.after.insert(slot, brush);
                } else {
                    result.cuts.insert(slot, brush);
                }
            }
        }
        ensure!(result.after.len() == dots.len(), "unexpected column");
        Ok(result)
    }

    fn level(&mut self, level: &Level, ways: Ways) -> Result<Stage> {
        let (mut m, support, change) = match level.anchor {
            Departure(..) => self.departures(level, ways)?,
            Ordinary(_) => {
                let p = self.drafts.take(level.anchor, ways)?;
                let change = self.cross(level, ways, &p.dots)?;
                (self.ordinary(p, level, ways)?, ways, change)
            }
            Payment(at, _) if self.table.packing.stem == Some(at) => return self.stem(level, ways),
            Payment(at, n) => {
                let e = &self.table.payments.ends[&at][n];
                let p = self.drafts.take(level.anchor, e.debts.ways)?;
                let change = self.cross(level, ways, &p.dots)?;
                let support = if e.arrows == 0 {
                    e.debts.ways
                } else {
                    e.arrows
                };
                (self.release(p, at, n)?, support, change)
            }
        };
        for d in &mut m.dots {
            d.after = change.after[&d.slot];
        }
        Ok(Stage::Point(m, support, change.cuts))
    }
}

impl On<Dot> {
    // A joined dot has no unique local installation or
    // destruction number. Each charge travels in its own row.
    fn finish(self, words: Vec<Word>, support: Ways) -> Result<Dot> {
        ensure!(!words.is_empty(), "unexplained dot");
        let (slot, through, label, own_track) = self
            .unanimous(|_, d| Some((d.slot, d.through, d.label.clone(), d.own_track)))
            .context("inconsistent dot role")?;
        let paid = (self.ways != support).then_some(self.ways);
        let witnesses = self.into_rows().flat_map(|(_, d)| d.witnesses).collect();
        Ok(Dot {
            slot,
            label,
            own_track,
            through,
            paid,
            witnesses,
            words,
            after: None,
            install: None,
            drop: None,
        })
    }
}

impl On<Vec<Sign>> {
    fn signs(self, support: Ways) -> Result<Vec<Sign>> {
        if self.ways == 0 {
            Ok(vec![])
        } else {
            self.common(support)
        }
    }
}
