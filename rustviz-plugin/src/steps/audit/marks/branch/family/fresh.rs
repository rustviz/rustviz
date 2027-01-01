//! A single destination supplied on two arms. Derive the need for
//! the common stem from actual reaching definitions, before looking
//! at any return glyph or counting any marks.
use super::*;
use crate::steps::{
    history::{End, Holder, Origin},
    words::Referent,
};

struct Tip {
    owner: Slot,
    issue: Site,
    call: Id,
    name: String,
    path: Site,
    operand: Site,
    row: usize,
}

pub(in crate::steps::audit::marks::branch) struct Return {
    pub owners: [Slot; 2],
    pub keys: [Fact; 2],
    pub call: Id,
    pub stem: Sentence,
    holder: Slot,
    arms: [Tip; 2],
    pub row: usize,
}

fn tip(f: &Function, v: &mut Visit<'_>, arm: usize, slot: Slot) -> Result<Tip> {
    let h = &v.history;
    let ([turn], [end]) = (h.turns.as_slice(), h.shared.ends.as_slice()) else {
        bail!("wrong number of supplying arms or ends")
    };
    let issue = end.issue;
    let End::Use(u) = end.point else {
        bail!("lost demand before a paired return")
    };
    let Holder::Argument { operand, call } = u.by else {
        bail!("no common call")
    };
    let Action::Read {
        source: input,
        receipt,
        ..
    } = h.events[operand].action
    else {
        bail!("missing input")
    };
    let Action::Borrow { source, access, .. } = h.events[issue].action else {
        bail!("missing fresh address")
    };
    ensure!(
        turn.arm == arm
            && turn.start <= issue
            && issue < receipt
            && receipt < turn.end
            && turn.end <= operand
            && h.shared.loans.len() == 1
            && h.shared.references.len() == 1
            && input.slot == slot
            && h.shared
                .references
                .get(&receipt)
                .is_some_and(|r| r.slot == slot && r.origin == Origin::Issue(issue))
            && access.direct_shared(),
        "not a fresh definition in this arm"
    );
    let owner = source.slot;
    let (name, path) = &v.c.calls[&call];
    let key = Fact::ReleaseAt(source.token.start, path.start);
    let id = *v.c.printed.get(&key).context("no return for this issue")?;
    let tr = v.c.transfers.get_mut(&id).context("no returning arrow")?;
    ensure!(
        tr.from == Subject::Call(call)
            && tr.to == Subject::Slot(owner)
            && !tr.moves
            && matches!(&tr.word.claim,Claim::Returned{access,still:None,..} if access.direct_shared())
            && tr.word.sites == [*path, source.token, input.token],
        "wrong returning arrow"
    );
    let change = v.c.columns[owner]
        .changes
        .iter_mut()
        .find(|d| d.words.iter().any(|w| w.fact == Fact::Release(0)))
        .context("missing change at alternative end")?;
    let [word] = &mut change.words[..] else {
        bail!("ambiguous change")
    };
    ensure!(
        word.claim == tr.word.claim && word.sites == tr.word.sites && change.row == tr.row,
        "inconsistent release"
    );
    let claim = Claim::SelectedEnd(f.bindings[owner].label.clone());
    tr.word.claim = claim.clone();
    word.claim = claim;
    Ok(Tip {
        owner,
        issue: source.token,
        call,
        name: name.clone(),
        path: *path,
        operand: input.token,
        row: tr.row,
    })
}

pub(super) fn derive(f: &Function, family: &mut Family<'_>) -> Result<Option<Return>> {
    let mut suppliers = BTreeMap::<Slot, BTreeSet<usize>>::new();
    for visit in &family.visits {
        let h = &visit.history;
        for r in h.shared.references.values() {
            if let Origin::Issue(i) = r.origin {
                let Action::Borrow { source, .. } = h.events[i].action else {
                    bail!("unknown supplier")
                };
                suppliers
                    .entry(r.slot)
                    .or_default()
                    .insert(source.token.start);
            }
        }
    }
    let different = suppliers
        .into_iter()
        .filter(|(_, s)| s.len() > 1)
        .collect::<Vec<_>>();
    if different.is_empty() {
        return Ok(None);
    }
    let [(r, sites)] = different.as_slice() else {
        bail!("multiple joined holders")
    };
    let [a, b] = &mut family.visits[..] else {
        bail!("unexpected arrival")
    };
    let (first, second) = (tip(f, a, 0, *r)?, tip(f, b, 1, *r)?);
    ensure!(
        first.name == second.name
            && first.row == second.row
            && first.path == second.path
            && first.operand == second.operand
            && sites
                .iter()
                .copied()
                .eq([first.issue.start, second.issue.start]),
        "different last uses or issue order"
    );
    let anchor = first.path.start;
    let (x, y) = (&first, &second);
    let stem = Sentence::at(
        Fact::OneEnd(anchor, x.issue.start, y.issue.start),
        Claim::OneReturn(x.name.clone()),
        x.path,
    )
    .to(Some(x.operand))
    .to(Some(x.issue))
    .to(Some(y.issue));
    Ok(Some(Return {
        owners: [x.owner, y.owner],
        keys: [
            Fact::ReleaseAt(x.issue.start, anchor),
            Fact::ReleaseAt(y.issue.start, anchor),
        ],
        call: x.call,
        stem,
        row: x.row,
        holder: *r,
        arms: [first, second],
    }))
}

impl Return {
    pub(super) fn answer(
        &self,
        f: &Function,
        g: &Arrivals<'_>,
        s: Slot,
    ) -> Result<Option<Sentence>> {
        let r = self.holder;
        let arms = &self.arms;
        let holder = &f.bindings[r];
        let var = &f.bindings[s];
        let key = Fact::Gap(g.first, s);
        let [x, y] = arms;
        if s == r {
            let [(1, a), (2, b)] = g.reasons.as_slice() else {
                bail!("missing arrival of r")
            };
            if matches!(line(a)?, Line::Empty(_)) {
                return Ok(None);
            }
            let left = &f.bindings[x.owner];
            let right = &f.bindings[y.owner];
            for (word, owner) in [(a, left), (b, right)] {
                ensure!(
                    matches!(line(word)?, Line::Reference(n,Referent::Local(t)) if n==&holder.label && t==&owner.label)
                        && word.sites == [holder.token, owner.token]
                        && g.state == Access::Read,
                    "wrong holder or referent"
                );
            }
            let claim = if x.owner == y.owner {
                a.claim.clone()
            } else {
                g.joined(Join::EitherOwner {
                    name: holder.label.clone(),
                    first: left.label.clone(),
                    second: right.label.clone(),
                })
            };
            return Ok(Some(
                Sentence::at(key, claim, holder.token)
                    .to(Some(left.token))
                    .to(Some(right.token))
                    .to(Some(x.issue))
                    .to(Some(y.issue)),
            ));
        }
        if g.reasons.is_empty() {
            return Ok(None);
        }
        let mut support = 0;
        for (bit, w) in &g.reasons {
            let t = &arms[bit.trailing_zeros() as usize];
            let Line::Borrowed {
                owner,
                holders,
                several: false,
                until,
                hidden,
                restriction,
            } = line(w)?
            else {
                bail!("expected one shared loan")
            };
            let mut links = vec![var.token];
            if let Some(other) = g.selector {
                links.push(f.bindings[other].token);
            }
            if !links.contains(&holder.token) {
                links.push(holder.token);
            }
            links.extend([t.path, t.issue]);
            ensure!(
                hidden == &g.winner
                    && s == t.owner
                    && owner == &var.label
                    && holders == std::slice::from_ref(&holder.label)
                    && until == &[t.row]
                    && restriction.mutable.is_none()
                    && !restriction.through
                    && w.sites == links,
                "wrong alternative loan at break"
            );
            support |= *bit;
        }
        let eligible = (x.owner == s) as Ways | (((y.owner == s) as Ways) << 1);
        ensure!(
            support == eligible && g.loss.empty == 0 && (support & g.loss.moved) == 0,
            "wrong alternatives"
        );
        let moved = if g.loss.moved == 0 {
            ensure!(
                g.state
                    == if g.selector.is_some() {
                        Access::Hidden
                    } else {
                        Access::Read
                    },
                "read lost or exclusive access granted"
            );
            None
        } else {
            let dates = g.loss.dates();
            ensure!(
                support | g.loss.moved == 3 && dates.len() == 1 && g.state == Access::None,
                "missing loss"
            );
            Some(dates[0])
        };
        let mut answer = g.reasons[0].1.clone();
        answer.fact = key;
        if support != 3 {
            answer.claim = g.joined(Join::MaybeBorrowed {
                owner: var.label.clone(),
                holder: holder.label.clone(),
                until: x.row,
                moved,
            });
        }
        for t in arms {
            if t.owner == s {
                answer = answer.to(Some(t.issue))
            }
        }
        Ok(Some(g.loss.link(answer)))
    }
}
