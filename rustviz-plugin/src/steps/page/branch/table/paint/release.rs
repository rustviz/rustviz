//! A return can have an arrow on a proper subset of the
//! arrivals owing the owner's dot. The two lists of witnesses
//! project the same release on those two supports.
use super::*;
use crate::steps::words::{Coverage, Remaining};
use collect::Parts;

struct Caption {
    fact: Fact,
    claim: Claim,
    sites: On<Vec<Site>>,
    later: On<Remaining>,
    identify: bool,
    together: Ways,
}

impl Caption {
    fn collect(
        owner: &On<Dot>,
        arrows: Ways,
        identify: bool,
        generation: Option<Id>,
        together: Ways,
    ) -> Result<Self> {
        let mut claims = On::default();
        let mut sites = On::default();
        let mut later = On::default();
        for (r, d) in owner.iter() {
            let [w] = d.words.as_slice() else {
                bail!("extra payment on a release")
            };
            let mut claim = w.claim.clone();
            let Claim::Release { issued, still, .. } = &mut claim else {
                bail!("not a release")
            };
            issued.clear();
            if let Some(p) = still.take() {
                later.put(r, p)?;
            }
            claims.put(r, claim)?;
            let Fact::ReleaseAt(issue, anchor) = w.fact else {
                bail!("no release links")
            };
            ensure!(
                w.pieces.len() >= 2 && w.pieces[0].start == anchor && w.pieces[1].start == issue,
                "wrong release links"
            );
            sites.put(r, w.pieces.clone())?;
        }
        let claim = claims.common(owner.ways)?;
        let anchor = sites
            .unanimous(|_, tokens| Some(tokens[0]))
            .context("different anchors")?
            .start;
        // The first bit gives the public name of the list.
        // The contents always come from *all* contributing rows.
        let (first, part) = sites.iter().next().context("empty release")?;
        let issue = part[1].start;
        let fact = if let Some(id) = generation {
            Fact::ReleaseFrom(issue, anchor, first.bit(), id)
        } else if arrows != 0 && arrows != owner.ways || sites.iter().any(|(_, p)| p != part) {
            Fact::ReleaseOn(issue, anchor, first.bit())
        } else {
            Fact::ReleaseAt(issue, anchor)
        };
        Ok(Self {
            fact,
            claim,
            sites,
            later,
            identify,
            together,
        })
    }

    fn word(&self, support: Ways) -> Result<Word> {
        ensure!(
            support != 0 && support & !self.sites.ways == 0,
            "wrong release support"
        );
        let mut claim = self.claim.clone();
        let Claim::Release {
            still,
            issued,
            why,
            together,
            ..
        } = &mut claim
        else {
            unreachable!()
        };
        let on = self.together & support;
        *together = (on != 0).then_some(Coverage {
            on,
            arrivals: support,
        });
        *still = common::remaining(&self.later, support)?;
        let mut pieces = vec![];
        for (r, tokens) in self.sites.iter() {
            if support & r.bit() == 0 {
                continue;
            }
            if self.identify || matches!(why, EndCause::Reassigned(None)) {
                issued.push(tokens[1].first);
            }
            if pieces.is_empty() || matches!(self.fact, Fact::ReleaseOn(..) | Fact::ReleaseFrom(..))
            {
                pieces.extend_from_slice(tokens);
            }
        }
        issued.sort_unstable();
        issued.dedup();
        Ok(Word {
            claim,
            pieces,
            fact: self.fact,
        })
    }
}

impl Page<'_, '_> {
    pub(super) fn release(&self, mut p: Parts, at: Date, n: usize) -> Result<Moment> {
        let t = self.table;
        let e = &t.payments.ends[&at][n];
        let owner = p
            .dots
            .remove(&e.owner)
            .context("release without a receiving dot")?;
        ensure!(
            owner.ways == e.debts.ways && p.arrows.ways == e.arrows,
            "wrong release contributions"
        );
        // The same written use can end several generations
        // of the same borrowing operation at once.
        let generation = e
            .debts
            .iter()
            .any(|(r, &id)| {
                let h = t.history(r);
                h.shared.ends[id].issue < h.first()
            })
            .then(|| {
                let (r, &id) = e.debts.iter().next().unwrap();
                t.history(r).shared.ends[id].issue
            });
        // Two obligations must overlap on a paid visit. Equal
        // line numbers or an alternative on a different visit
        // alone never make a simultaneous end.
        let mut together = 0;
        for (r, &id) in e.debts.iter() {
            let h = t.history(r);
            let source = |k: usize| {
                let Action::Borrow { source, .. } = h.events[h.shared.ends[k].issue].action else {
                    unreachable!()
                };
                source.token
            };
            if t.payments.ends[&at].iter().any(|other| {
                other.owner == e.owner
                    && other
                        .debts
                        .get(r)
                        .is_some_and(|&k| k != id && source(k) == source(id))
            }) {
                together |= r.bit();
            }
        }
        let caption = Caption::collect(
            &owner,
            e.arrows,
            t.packing.identify.contains(&(at, n)),
            generation,
            together,
        )?;
        let text = caption.word(owner.ways)?;
        let support = if e.arrows == 0 { owner.ways } else { e.arrows };
        let mut dots = vec![owner.finish(vec![text], support)?];
        let arrow = if e.arrows != 0 {
            let w = caption.word(e.arrows)?;
            let mut arrows = On::default();
            for (r, mut a) in p.arrows.into_rows() {
                ensure!(
                    a.word.pieces == caption.sites.get(r).unwrap().as_slice(),
                    "different arrow witnesses"
                );
                a.word = w.clone();
                arrows.put(r, a)?;
            }
            let a = arrows.common(e.arrows)?;
            if let Port::Column(s) = a.from {
                if s != e.owner {
                    let sender = p.dots.remove(&s).context("missing sender")?;
                    ensure!(sender.ways == e.arrows, "wrong sending visits");
                    dots.push(sender.finish(vec![w], support)?);
                }
            }
            Some(a)
        } else {
            None
        };
        ensure!(p.dots.is_empty(), "unexpected extra release endpoint");
        Ok(Moment {
            row: p.row,
            dots,
            arrow,
            signs: p.signs.signs(support)?,
        })
    }

    pub(super) fn stem(&mut self, level: &Level, ways: Ways) -> Result<Stage> {
        let mut parts = vec![];
        let mut columns = BTreeMap::new();
        for &key in &level.parts {
            let Payment(at, n) = key else {
                bail!("unrelated action at a stem")
            };
            let e = &self.table.payments.ends[&at][n];
            let mut p = self.drafts.take(key, e.debts.ways)?;
            let d = p.dots.remove(&e.owner).context("missing tip")?;
            ensure!(
                p.dots.is_empty() && columns.insert(e.owner, d).is_none(),
                "overlapping tips"
            );
            parts.push((e.debts.ways, e.owner, p, at, n));
        }
        let transition = self.cross(level, ways, &columns)?;
        ensure!(transition.cuts.is_empty(), "loss at an alternative return");
        parts.sort_by_key(|(support, ..)| *support);
        let mut tips = vec![];
        let mut call = None;
        let mut issues = vec![];
        let mut links = vec![];
        for (bit, s, mut p, at, n) in parts {
            p.dots.insert(s, columns.remove(&s).unwrap());
            let mut m = self.release(p, at, n)?;
            let w = &mut m.arrow.as_mut().context("missing arrow on a tip")?.word;
            let Claim::Release {
                why: EndCause::Call(name),
                owner,
                ..
            } = &w.claim
            else {
                bail!("missing call at a stem")
            };
            ensure!(w.pieces.len() == 3, "missing operand of the call");
            let shared = (name.clone(), w.pieces[0], w.pieces[2]);
            ensure!(
                call.get_or_insert_with(|| shared.clone()) == &shared,
                "different calls on two tips"
            );
            issues.push(w.pieces[1].start);
            links.push(w.pieces[1]);
            w.claim = Claim::SelectedEnd(owner.clone());
            m.dots[0].words[0] = w.clone();
            m.dots[0].after = transition.after[&s];
            tips.push((bit, m));
        }
        let (name, anchor, argument) = call.context("no stem")?;
        let tips: Box<[_; 2]> = tips
            .into_boxed_slice()
            .try_into()
            .map_err(|_| anyhow::anyhow!("wrong number of tips"))?;
        let stem = Word::new(
            Fact::OneEnd(anchor.start, issues[0], issues[1]),
            Claim::OneReturn(name),
            anchor,
        )
        .also(argument)
        .also(links[0])
        .also(links[1]);
        Ok(Stage::Return { stem, tips })
    }
}
