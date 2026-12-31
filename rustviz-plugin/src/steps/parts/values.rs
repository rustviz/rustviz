//! Follow each original String forwards. A reference copy forks the
//! issue tree without transferring the String. Look backwards for
//! the *first* direct demand and the next use of each current holder.
use super::*;
use anyhow::{bail, ensure, Context, Result};

pub(super) fn evaluate(f: &Function) -> Result<History> {
    let mut owners: Vec<_> = (0..f.product.fields.len()).map(Place::Field).collect();
    let mut receipts: Vec<Receipt> = vec![];
    let mut loans = BTreeMap::<Slot, Loan>::new();
    for (i, s) in f.statements.iter().enumerate() {
        let into = i + 1;
        let (field, issue) = match (s.mode, s.from) {
            (Mode::Move, Place::Field(k)) => {
                let owner = owners.get_mut(k).context("missing part")?;
                ensure!(*owner == s.from, "second move");
                *owner = Place::Root(into);
                for loan in loans.values_mut().filter(|l| l.field == k) {
                    loan.loss = Some(into);
                }
                (k, None)
            }
            (Mode::Borrow, Place::Field(k)) => {
                ensure!(owners.get(k) == Some(&s.from), "borrow of a hole");
                loans.insert(
                    into,
                    Loan {
                        field: k,
                        holders: vec![into],
                        last: into,
                        loss: None,
                    },
                );
                (k, Some(into))
            }
            (Mode::Copy, Place::Root(slot)) if slot > 0 => {
                let id = receipts
                    .get(slot - 1)
                    .and_then(|r| r.issue)
                    .context("copy supplier")?;
                let loan = loans.get_mut(&id).context("no issue")?;
                ensure!(loan.loss.is_none(), "invalid pointer");
                loan.holders.push(into);
                loan.last = into;
                (loan.field, Some(id))
            }
            _ => bail!("unexpected operand"),
        };
        receipts.push(Receipt {
            from: s.from,
            mode: s.mode,
            into,
            field,
            issue,
        });
    }

    let mut gaps = vec![];
    let mut future = BTreeMap::new();
    let mut rest = receipts.iter().rev().peekable();
    let binding_mutable = f.bindings[0].mutable;
    for &at in f.breaks.iter().rev() {
        while let Some(op) = rest.next_if(|op| op.into > at.after) {
            future.insert(op.from, op.into);
        }
        let mut fields = vec![];
        for (k, owner) in owners.iter().enumerate() {
            let place = Place::Field(k);
            let losses = match *owner {
                Place::Root(slot) if slot <= at.after => vec![slot],
                _ => vec![],
            };
            let mut keepers = vec![];
            for (&issue, loan) in loans.iter().filter(|(_, l)| l.field == k) {
                for &holder in loan.holders.iter().take_while(|&&s| s <= at.after) {
                    if let Some(&next) = future.get(&Place::Root(holder)) {
                        keepers.push(Keeper {
                            issue,
                            holder,
                            next,
                        });
                    }
                }
            }
            let read = losses.is_empty();
            let assign = binding_mutable && keepers.is_empty();
            let demand = future.get(&place).copied();
            fields.push(Answer {
                place,
                read,
                mutable: read && assign,
                take: read && keepers.is_empty() && demand.is_none(),
                assign,
                losses,
                keepers,
                demand,
            });
        }
        let whole = Answer {
            place: Place::Root(0),
            read: fields.iter().all(|x| x.read),
            mutable: fields.iter().all(|x| x.mutable),
            take: fields.iter().all(|x| x.take),
            assign: fields.iter().all(|x| x.assign),
            losses: fields
                .iter()
                .flat_map(|x| x.losses.iter().copied())
                .collect(),
            keepers: fields
                .iter()
                .flat_map(|x| x.keepers.iter().copied())
                .collect(),
            demand: fields.iter().filter_map(|x| x.demand).min(),
        };
        let mut answers = vec![whole];
        answers.extend(fields);
        for r in &receipts[..at.after] {
            let loss = r
                .issue
                .and_then(|issue| loans[&issue].loss)
                .filter(|&k| k <= at.after);
            answers.push(Answer {
                place: Place::Root(r.into),
                read: loss.is_none(),
                mutable: false,
                take: loss.is_none(),
                assign: false,
                losses: loss.into_iter().collect(),
                keepers: vec![],
                demand: None,
            });
        }
        gaps.push(Gap { at, answers });
    }
    gaps.reverse();

    // Deposit each occurrence once, at the close of its final owner.
    // Iterating the partition in field order fixes the order in p.
    let mut closes: Vec<_> = (0..f.bindings.len())
        .map(|slot| Close {
            slot,
            drops: vec![],
        })
        .collect();
    for (field, &place) in owners.iter().enumerate() {
        let slot = match place {
            Place::Root(s) => s,
            Place::Field(_) => 0,
        };
        closes[slot].drops.push(Destruction { place, field });
    }
    closes.reverse();
    Ok(History {
        receipts,
        owners,
        loans,
        gaps,
        closes,
    })
}
