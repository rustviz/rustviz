//! Read the qualifications in the actual caption before asking for
//! the combined Claim. The grammar still checks every word. Here the
//! witnesses are the individual exits and the old occupants of writes.
use super::*;
use history::{Action, Cause, Mode, State};

pub(super) fn check(
    dot: &family::Dot,
    visits: &[Visit<'_>],
    f: &Function,
    s: Slot,
    fact: Fact,
    caption: &Caption,
) -> Result<()> {
    let Some(b) = f.bindings.get(s) else {
        return Ok(()); // results and temporaries
    };
    let end = fact == Fact::End(s);
    if !end && dot.destroyed == 0 {
        ensure!(
            !caption
                .items
                .iter()
                .any(|w| matches!(w.fact, Fact::Prior(_))),
            "drop with no witness"
        );
        return Ok(());
    }

    // A write through a pointer replaces the referent. Every visit
    // reaches the same initialized object type and owes a drop if
    // and only if that type needs one. Its statement includes both
    // actions. There is no preceding replacement of the pointer.
    if !end
        && dot.changes.iter().any(|&(v, i)| {
            let visit = &visits[v];
            visit.c.columns[s].changes[i].through(&visit.history, s)
        })
    {
        let Kind::Mutable(ty) = &b.ty else {
            bail!("drop through an immutable place")
        };
        ensure!(
            drops(&Kind::Value(ty.clone()))
                && dot.destroyed == dot.ways
                && caption.items.len() == 1,
            "partial or repeated indirect drop"
        );
        for &(v, i) in &dot.changes {
            let visit = &visits[v];
            let c = &visit.c.columns[s].changes[i];
            let d = c.destruction.context("missing indirect drop")?;
            let h = &visit.history;
            let Action::Store {
                target, receipt, ..
            } = h.events[c.order].action
            else {
                bail!("projected drop without a store")
            };
            let (object, _) = h.indirect.get(&c.order).context("missing referent")?;
            let (shown, ty) = match &c.words[0].claim {
                Claim::IndirectWrite(p, ty, _)
                | Claim::Finish {
                    to: crate::steps::words::Delivery::Through(p),
                    ty,
                    ..
                } => (p, ty),
                _ => bail!("missing projected delivery"),
            };
            ensure!(
                d < c.order
                    && target.slot == s
                    && h.events[d].action == Action::DropThrough { target, receipt }
                    && shown == object
                    && drops(ty),
                "drop of a different object"
            );
            let owner = object
                .owner
                .as_ref()
                .map_or_else(String::new, |v| format!(" of {v}"));
            ensure!(
                caption.items[0]
                    .text
                    .starts_with(&format!("The old value{owner} is dropped. Then ")),
                "wrong order of referent replacement"
            );
        }
        return Ok(());
    }
    let mut empty = false;
    let mut destroyed = 0;
    let mut moves = BTreeSet::new();
    let mut all_moved = true;
    for &(v, i) in &dot.changes {
        let h = &visits[v].history;
        let change = &visits[v].c.columns[s].changes[i];
        let full = if end {
            let state = h.exit[s];
            if let State::Moved(k) = state {
                moves.insert(h.events[k].row);
            } else {
                all_moved = false;
            }
            empty |= state == State::Empty;
            matches!(state, State::Full(_))
        } else {
            // On a replacement, look back from *this* write. Another
            // write or a move ends the search, even on the same row.
            let j = change.order;
            ensure!(
                matches!(h.events[j].action, Action::Write { target, .. } if target.slot == s),
                "replacement without a write"
            );
            let opened = if b.scope == f.body.block { 0 } else { h.first };
            let last = h.events[opened..j]
                .iter()
                .rev()
                .find_map(|e| match e.action {
                    Action::Enter { slot } if slot == s => Some(true),
                    Action::Write { target, .. } if target.slot == s => Some(true),
                    Action::Read {
                        source,
                        mode: Mode::Move,
                        ..
                    } if source.slot == s => Some(false),
                    _ => None,
                });
            empty |= last.is_none();
            last == Some(true)
        };
        if full && drops(&b.ty) {
            let d = change.destruction.context("missing drop")?;
            let cause = if end {
                Cause::Exit(s)
            } else {
                Cause::Replace(s)
            };
            ensure!(
                d < change.order
                    && matches!(&h.events[d].action, Action::Drop { cause: c, .. } if *c == cause),
                "drop on the wrong occasion"
            );
            destroyed |= 1 << v;
        }
    }
    ensure!(dot.destroyed == destroyed, "drops on different visits");
    let item = caption.items.first().context("missing statement")?;
    let text = if end {
        let due = dot
            .changes
            .iter()
            .filter_map(|&(v, i)| {
                let effect = &visits[v].c.columns[s].changes[i];
                match effect.words.get(1)?.fact {
                    Fact::Storage(_, n) => Some((1u64 << v, n)),
                    _ => None,
                }
            })
            .collect::<Vec<_>>();
        let mut charged = 0;
        for item in &caption.items[1..] {
            let (slot, n, ways) = match item.fact {
                Fact::StorageAt(slot, n) => (slot, n, dot.ways),
                Fact::StorageOn(slot, n, w) => (slot, n, w),
                _ => bail!("additional end claim"),
            };
            ensure!(
                matches!(b.ty, Kind::Mutable(_))
                    && destroyed == 0
                    && slot == s
                    && n != 0
                    && ways != 0
                    && ways & !dot.ways == 0
                    && charged & ways == 0,
                "wrong storage loss"
            );
            let runs = due
                .iter()
                .filter_map(|&(v, count)| (v & ways != 0).then_some(count))
                .collect::<Vec<_>>();
            ensure!(
                runs.len() == ways.count_ones() as usize,
                "storage on a missing visit"
            );
            if matches!(item.fact, Fact::StorageAt(..)) {
                ensure!(runs.iter().all(|&count| count == n), "wrong run length");
            } else {
                ensure!(
                    runs.into_iter().sum::<usize>() == n,
                    "wrong number of retired loans"
                );
            }
            charged |= ways;
        }
        ensure!(
            charged == due.iter().fold(0, |m, x| m | x.0),
            "unpaid storage ends"
        );
        item.text
            .strip_prefix(&b.label)
            .and_then(|s| s.strip_prefix(" goes out of scope."))
            .context("missing scope end")?
            .trim_start()
    } else {
        ensure!(
            matches!(item.fact, Fact::Prior(_)) && caption.items.len() > 1,
            "old value must precede installation"
        );
        item.text.as_str()
    };
    if destroyed == 0 {
        return moved(text, all_moved, moves);
    }
    let before_exit = !end
        && dot.changes.iter().all(|&(v, i)| {
            let h = &visits[v].history;
            h.to.is_some()
                || h.departure
                    .is_some_and(|d| visits[v].c.columns[s].changes[i].order < d.first)
        });
    if destroyed != dot.ways
        && b.ty == Kind::STRING
        && destroyed == dot.ways & family::skipped(visits, f)
    {
        let expected = if end {
            "Its String is dropped here only after zero iterations."
        } else {
            "The old String is dropped here only after zero iterations."
        };
        ensure!(text == expected, "wrong age for old String");
    } else if destroyed != dot.ways
        && b.ty == Kind::STRING
        && before_exit
        && destroyed == dot.ways & family::initial(visits)
    {
        ensure!(
            text == "The old String is dropped here only in the first iteration.",
            "wrong age for old String"
        );
    } else if destroyed != dot.ways {
        let owner = if end { "it" } else { &b.label };
        // Strip the label before interpreting 'still'. It can itself
        // be the name of the variable.
        let rest = text
            .strip_prefix("If ")
            .and_then(|s| s.strip_prefix(owner))
            .context("unqualified partial drop")?;
        let predicate = match rest.strip_prefix(" still") {
            Some(t) if !empty => t,
            None if empty => rest,
            _ => bail!("wrong prior possession"),
        };
        let finish = if end {
            " is dropped here."
        } else {
            " is dropped first."
        };
        ensure!(
            (predicate.starts_with(" owns ") || predicate.starts_with(" has "))
                && predicate.ends_with(finish),
            "wrong qualification or order"
        );
    } else {
        ensure!(
            text.starts_with("The ") || end && text.starts_with("Its "),
            "qualified universal drop"
        );
        ensure!(
            text.ends_with(" is dropped here.") || !end && text.ends_with(" is dropped."),
            "wrong drop occasion"
        );
    }
    Ok(())
}

// The vocabulary reports one date, two dates, or the latest bound.
fn moved(text: &str, all: bool, rows: BTreeSet<usize>) -> Result<()> {
    if rows.is_empty() {
        ensure!(text.is_empty(), "unsupported exit claim");
        return Ok(());
    }
    let rest = text
        .strip_prefix("Its String")
        .or_else(|| text.strip_prefix("Its value"))
        .context("missing lost occupant")?;
    let when = rest
        .strip_prefix(if all {
            " moved on L"
        } else {
            " may have moved on L"
        })
        .context("wrong certainty of move")?;
    let date = when
        .split_once(',')
        .map_or(when, |(line, _)| line)
        .trim_end_matches('.');
    let last = rows.last().unwrap();
    let valid = match rows.len() {
        1 => date == last.to_string(),
        2 => date == format!("{} or L{last}", rows.first().unwrap()),
        _ => date == format!("{last} or earlier"),
    };
    ensure!(valid, "wrong move dates");
    Ok(())
}
