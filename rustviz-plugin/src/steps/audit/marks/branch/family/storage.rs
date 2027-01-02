//! Read two separate sets at the close. A visitor can require
//! the original object without owing a payment on the pointer.
use super::*;
use crate::steps::words::{KeptBy, Survival};

pub(super) fn survivors(
    f: &Function,
    s: Slot,
    ways: Ways,
    storage: &[(usize, Sentence)],
    visits: &[Visit<'_>],
) -> Result<Vec<Sentence>> {
    if storage.is_empty() {
        return Ok(vec![]);
    }
    let mut lengths = BTreeSet::new();
    let mut total = 0;
    let mut paid = 0;
    for (v, w) in storage {
        let bit = 1 << v;
        let Fact::StorageAt(slot, n) = w.fact else {
            bail!("wrong end")
        };
        let Claim::Survives {
            how: Survival::Certain { owners, .. },
            ..
        } = &w.claim
        else {
            bail!("wrong extra claim")
        };
        ensure!(
            slot == s
                && n > 0
                && bit & ways == bit
                && owners.as_slice() == std::slice::from_ref(visits[*v].c.after[&s].subject())
                && visits[*v].c.after[&s].payments.len() == n,
            "wrong payment at storage death"
        );
        ensure!(bit & paid == 0, "overlapping payments");
        paid |= bit;
        total += n;
        lengths.insert(n);
    }
    let mut comes = Vec::new();
    let mut seen = BTreeMap::<KeptBy, Vec<usize>>::new();
    for (v, visit) in visits.iter().enumerate() {
        if ways & (1 << v) != 0 {
            if let Some(after) = visit.c.after.get(&s) {
                comes.push(v);
                for &key in after.users.keys() {
                    seen.entry(key).or_default().push(v);
                }
            }
        }
    }
    let mask = |vv: &[usize]| vv.iter().fold(0u64, |r, i| r | 1 << i);
    let support = mask(&comes);
    ensure!(paid & !support == 0, "no object for a payment");
    let mut classes = vec![(comes, vec![])];
    for (who, on) in seen {
        if let Some((_, users)) = classes.iter_mut().find(|(a, _)| *a == on) {
            users.push(who);
        } else {
            classes.push((on, vec![who]));
        }
    }

    let mut words = vec![];
    for (ordinal, (occurs, users)) in classes.into_iter().enumerate() {
        let fact = if ordinal != 0 {
            Fact::StorageFor(s, mask(&occurs))
        } else if paid != support {
            Fact::StorageAcross(s, total, paid, support)
        } else if paid == ways && lengths.len() == 1 {
            Fact::StorageAt(s, *lengths.first().unwrap())
        } else {
            Fact::StorageOn(s, total, paid)
        };
        let contracts = occurs.iter().map(|&v| &visits[v].c.after[&s]);
        let first = contracts.clone().next().context("empty reason")?;
        let mut held = vec![];
        let mut waiting = vec![];
        let mut used = true;
        for &k in &users {
            let text = &first.users[&k].name;
            ensure!(
                contracts.clone().all(|a| a.users[&k].name == *text),
                "different users of one borrow"
            );
            let actual = contracts.clone().all(|a| a.users[&k].actual);
            used &= actual;
            if matches!(k, KeptBy::Call(_)) && actual {
                waiting.push(text.clone());
            } else {
                held.push(text.clone());
            }
        }
        let mut alternatives = BTreeSet::new();
        let mut sites = Vec::new();
        for a in contracts {
            let positions = a
                .roots
                .iter()
                .map(|&(s, _)| f.bindings[s].token.start)
                .collect::<Vec<_>>();
            alternatives.insert((positions, a.subject().clone()));
            for site in a.sites(f, &users, ordinal == 0) {
                if !sites.contains(&site) {
                    sites.push(site);
                }
            }
        }
        let mut owners = Vec::new();
        for (_, object) in alternatives {
            if !owners.contains(&object) {
                owners.push(object);
            }
        }
        let how = if ordinal != 0 {
            Survival::Reason
        } else if ways == support {
            Survival::Certain { owners, used }
        } else {
            Survival::Possible(f.bindings[s].label.clone())
        };
        words.push(Sentence {
            fact,
            claim: Claim::Survives { how, held, waiting },
            sites,
        });
    }
    Ok(words)
}
