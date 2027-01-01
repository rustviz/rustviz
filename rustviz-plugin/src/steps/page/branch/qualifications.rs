//! A single operation can outlive different earlier loans. Preserve
//! the support of each claim about the state on either side.
use super::*;
use crate::steps::words::{Readers, Remaining};

pub(super) type Point<'a> = (Ways, &'a History, Moment);

// Activation and the loan of the operand itself are unconditional.
// What remains at return, or still has to finish before activation,
// is a statement about all the arrivals at this operation.
pub(super) fn call(first: &mut Moment, rest: &[Point<'_>]) {
    let Some(arrow) = &mut first.arrow else {
        return;
    };
    let w = &mut arrow.word;
    let Claim::CallBorrow { readers, still, .. } = &mut w.claim else {
        return;
    };
    let mut varies = false;
    let mut names = BTreeSet::new();
    if let Some(Readers::Present { holders, .. }) = readers.as_ref() {
        names.extend(holders.iter().cloned());
    }
    for (_, _, m) in rest {
        let other = &m.arrow.as_ref().unwrap().word;
        let Claim::CallBorrow {
            readers: earlier,
            still: later,
            ..
        } = &other.claim
        else {
            unreachable!()
        };
        merge(still, *later);
        varies |= *readers != *earlier;
        if let Some(Readers::Present { holders, .. }) = earlier {
            names.extend(holders.iter().cloned());
            for &s in &other.pieces {
                if !w.pieces.contains(&s) {
                    w.pieces.push(s);
                }
            }
        }
    }
    if varies {
        *readers = Some(Readers::Possible(names.into_iter().collect()));
    }
    first.dots[0].words[0] = w.clone();
}

// The tooltip is shared by every arrival at the brace. Two
// different objects can have exactly the same remaining holders.
// Give that reason once and keep every issuing site. A varying
// run records the total number of incidences in the stated set.
pub(super) fn storage(dot: &mut Dot, i: usize, first: Ways, rest: &[Point<'_>], all: Ways) {
    let mut groups = Vec::<(Word, Ways, usize, bool)>::new();
    let initial = dot.words.pop_if(|w| matches!(w.fact, Fact::StorageAt(..)));
    for (bit, w) in initial.as_ref().map(|w| (first, w)).into_iter().chain(
        rest.iter()
            .filter_map(|(b, _, m)| Some((*b, m.dots[i].words.get(1)?))),
    ) {
        let Fact::StorageAt(_, n) = w.fact else {
            unreachable!()
        };
        let Claim::Survives {
            owners,
            lifetime,
            held,
            waiting,
            ..
        } = &w.claim
        else {
            unreachable!()
        };
        let Some((group, mask, total, same)) = groups.iter_mut().find(|(g, ..)| {
            matches!(&g.claim,
            Claim::Survives{held:h,waiting:c,..} if h==held && c==waiting)
        }) else {
            groups.push((w.clone(), bit, n, true));
            continue;
        };
        *same &= group.fact == w.fact;
        *mask |= bit;
        *total += n;
        let Claim::Survives {
            owners: roots,
            lifetime: only,
            ..
        } = &mut group.claim
        else {
            unreachable!()
        };
        *only |= lifetime;
        if !roots.contains(&owners[0]) {
            roots.push(owners[0].clone());
        }
        for &p in &w.pieces {
            if !group.pieces.contains(&p) {
                group.pieces.push(p);
            }
        }
    }
    for (mut w, support, total, uniform) in groups {
        if support != all || !uniform {
            let Claim::Survives { possible, .. } = &mut w.claim else {
                unreachable!()
            };
            *possible = support != all;
            w.fact = Fact::StorageOn(dot.slot, total, support);
        }
        dot.words.push(w);
    }
}

// A release can be certain even though the continuation of a
// different restriction after that release is only possible.
pub(super) fn merge(first: &mut Option<Remaining>, later: Option<Remaining>) {
    if *first != later {
        debug_assert!(
            first.is_none() || later.is_none() || first.unwrap().place == later.unwrap().place
        );
        let mut r = first.or(later).unwrap();
        r.possible = true;
        *first = Some(r);
    }
}
