//! The assertions of an editable line. The grammar checks the visible
//! words against this closed vocabulary. Check what they *say* against
//! this answer, even if both sides have chosen the same wrong words.
use super::*;
use crate::steps::{
    history::{Answer, Through},
    words::Line,
};

impl Contract {
    pub(in crate::steps::audit) fn statements(&self, f: &Function, h: &Facts<'_>) -> Result<()> {
        let mut columns: Vec<_> = self.columns.iter().map(|c| c.intervals.iter()).collect();
        for (i, gap) in h.gaps.iter().enumerate() {
            for (&root, parent) in gap.active.iter().zip(&gap.slots) {
                let family = self
                    .places
                    .families
                    .get(&root)
                    .map_or(std::slice::from_ref(&root), Vec::as_slice);
                for &s in family {
                    let p = self.places.place(s);
                    let a = match p.field {
                        Some(k) => &parent.fields[k],
                        None => parent,
                    };
                    let col = &self.columns[s];
                    let interval = columns[s].next().context("missing statement answer")?;
                    ensure!(
                        interval.word.fact == Fact::Gap(i, s)
                            && (interval.first, interval.last) == (gap.first, gap.last),
                        "wrong statement or column"
                    );
                    interval
                        .assertions(f, h, p, self, parent, a)
                        .with_context(|| format!("words for {} on L{}", col.label, gap.first))?;
                }
            }
        }
        ensure!(
            columns.iter_mut().all(|c| c.next().is_none()),
            "extra statement answer"
        );
        Ok(())
    }
}

// Exactly the object table used for stores, calls and starred dots.
// A literal has no slot. A borrow from an incoming reference can
// reach a parameter via intermediate names already out of scope.
fn points_to(f: &Function, h: &Facts<'_>, a: &Answer, target: &Referent) -> bool {
    let State::Full(receipt) = a.state else {
        return false;
    };
    let Some((expected, _)) = h.referents.get(&receipt) else {
        return false;
    };
    if expected != target {
        return false;
    }
    let root = h.shared.targets.get(&receipt);
    match (target, root) {
        (Referent::Literal, None) => h
            .shared
            .references
            .get(&receipt)
            .is_some_and(|r| r.origin == Origin::Literal),
        (Referent::Local(_), Some(p)) => !reference(&f.bindings[p.root].ty) || !p.path.is_empty(),
        (Referent::External(t), Some(p)) => {
            p.root < f.parameters
                && reference(&f.bindings[p.root].ty)
                && h.shared.references.get(&receipt).is_some_and(
                    |r| matches!(&f.bindings[r.slot].ty,Kind::Mutable(u)|Kind::Shared(u) if t==u),
                )
        }
        _ => false,
    }
}

impl Interval {
    fn assertions(
        &self,
        f: &Function,
        h: &Facts<'_>,
        p: history::Subject,
        contract: &Contract,
        parent: &Answer,
        a: &Answer,
    ) -> Result<()> {
        let col = &contract.columns[contract.places.column(p)];
        let s = p.slot;
        let Claim::AtBreak(line, rights) = &self.word.claim else {
            bail!("missing line explanation");
        };
        let b = &f.bindings[s];
        // Do not use Answer::permissions here. Even a genuine grant
        // could have been borrowed from a different slot or break.
        let offer = a.assign
            && !(p.field.is_none() && s < f.parameters && matches!(b.ty, Kind::Mutable(_)));
        ensure!(
            rights.offers_assignment() == offer,
            "wrong offer of reassignment"
        );
        ensure!(
            rights.read() == a.read && rights.through() == a.through,
            "wrong permission to read or to use the pointer"
        );

        // Silence leaves assignment open. Even a thick line promises
        // only reading, assignment and an exclusive borrow.
        let full = matches!(a.state, State::Full(_));
        let available = a.read && full && a.hidden_by.is_none() && a.invalid.is_none();
        let valid = match self.state {
            Access::ReadWrite => available && a.exclusive && a.assign,
            Access::Read => available && !a.exclusive,
            Access::Hidden => full && a.hidden_by.is_some() && !a.read && !a.exclusive,
            Access::None => !a.read && !a.exclusive,
        };
        ensure!(valid, "line contradicts the answer");

        let hidden = a.hidden_by.map(|x| (&b.spelling, &f.bindings[x].label));
        let selected =
            |pair: &Option<(String, String)>| pair.as_ref().map(|(x, y)| (x, y)) == hidden;
        let free = a.invalid.is_none() && a.demands.is_empty();
        let no_use = !a.read
            && !a.exclusive
            && a.take != Some(true)
            && a.through.is_none_or(|t| !t.read && !t.write);
        let label = &col.label;
        let valid = match line {
            Line::MissingRoot {
                field,
                owner,
                moved,
                hidden,
            } => {
                let absent_state = if owner == &b.label {
                    Some(parent.state)
                } else {
                    p.field.and_then(|j| b.members.iter().enumerate().find_map(|(i,m)|{
                        (i!=j && b.members[j].path.starts_with(&m.path)
                        && *owner==format!("{}.{}",b.label,m.name)
                        && matches!(parent.fields[i].state,State::Moved(k) if h.events[k].action.selection().is_some_and(|(_,s)|s.index==i)))
                            .then_some(parent.fields[i].state)
                    }))
                };
                let absent = match (absent_state, moved) {
                    (Some(State::Empty), None) => true,
                    (Some(State::Moved(k)), Some(line)) => *line == h.events[k].row,
                    _ => false,
                };
                p.field.is_some()
                    && field == label
                    && absent
                    && Some(a.state) == absent_state
                    && free
                    && no_use
                    && !a.assign
                    && selected(hidden)
            }
            Line::Record(r) => {
                let partial = matches!(a.state, State::Partial(_));
                let mut missing = r.missing.iter();
                let mut readable = r.readable.iter();
                let mut movable = r.movable.iter();
                let mut refill = r.refill.iter();
                if partial || (!a.read && a.hidden_by.is_none()) {
                    ensure!(
                        no_use && parent.fields.len() == b.members.len(),
                        "wrong partial value"
                    );
                    for (i, (m, child)) in b.members.iter().zip(&parent.fields).enumerate() {
                        if let Some(j) = p.field {
                            if i == j || !m.path.starts_with(&b.members[j].path) {
                                continue;
                            }
                        }
                        let enclosing = &m.path[..m.path.len() - 1];
                        let above = b
                            .members
                            .binary_search_by(|q| q.path.as_slice().cmp(enclosing))
                            .ok()
                            .map_or(parent, |j| &parent.fields[j]);
                        if matches!(above.state, State::Moved(_)) {
                            continue;
                        }
                        let place = format!("{}.{}", b.label, m.name);
                        if let State::Moved(k) = child.state {
                            ensure!(
                                missing.next() == Some(&(place.clone(), h.events[k].row)),
                                "wrong hole"
                            );
                            if child.assign {
                                ensure!(refill.next() == Some(&place), "wrong refill");
                            }
                        }
                        if child.read && !above.read {
                            ensure!(readable.next() == Some(&place), "wrong readable field");
                        }
                        if child.take == Some(true) && above.take != Some(true) {
                            ensure!(movable.next() == Some(&place), "wrong take");
                        }
                    }
                }
                let due: BTreeSet<_> = a.demands.iter().map(|d| d.issue).collect();
                let mut all_through = true;
                for (&issue, loan) in due.iter().zip(&r.loans) {
                    let p = h.shared.loans[&issue].place();
                    let history::Action::Borrow { access, .. } = h.events[issue].action else {
                        bail!("missing loan")
                    };
                    all_through &= access.through;
                    let subject = match p.field {
                        None => b.label.clone(),
                        Some(i) => format!("{}.{}", b.label, b.members[i].name),
                    };
                    let date = a
                        .demands
                        .iter()
                        .filter(|d| d.issue == issue)
                        .map(|d| h.through_use[&d.by])
                        .max()
                        .context("no keeper")?;
                    ensure!(
                        p.slot == s
                            && loan.place == subject
                            && loan.access.kind == access.kind
                            && loan.access.through == (p.field.is_none() && access.through)
                            && !loan.holders.is_empty()
                            && h.events[date].row == loan.until,
                        "loan on another place"
                    );
                }
                // Writes to the binding are shallow. A loan on *r
                // or r.x can coexist with that write. A loan on r
                // itself, e.g. a pending format argument, cannot.
                let shallow = p.field.is_none() && a.through.is_some() && all_through;
                r.name == *label
                    && selected(&r.hidden)
                    && a.invalid.is_none()
                    && !a.exclusive
                    && a.take != Some(true)
                    && partial == !r.missing.is_empty()
                    && (partial || full && !due.is_empty() && (!a.assign || shallow))
                    && due.len() == r.loans.len()
                    && missing.next().is_none()
                    && readable.next().is_none()
                    && movable.next().is_none()
                    && refill.next().is_none()
            }
            Line::Empty(x) => {
                x == label && free && hidden.is_none() && a.state == State::Empty && no_use
            }
            Line::Full(x, t) => x == label && free && available && t == &col.kind && !reference(t),
            Line::Reference(x, target) => {
                x == label
                    && free
                    && available
                    && matches!(b.ty, Kind::Shared(_))
                    && points_to(f, h, a, target)
            }
            Line::MutableReference(x, target) => {
                x == label
                    && points_to(f, h, a, target)
                    && free
                    && available
                    && a.through
                        == Some(Through {
                            read: true,
                            write: true,
                        })
            }
            Line::Lost { name, line } => {
                name == label
                    && free
                    && hidden.is_none()
                    && no_use
                    && matches!(a.state, State::Moved(k) if h.events[k].row == *line)
            }
            Line::Shadow {
                name,
                value,
                spelling,
                by,
            } => {
                let occupied = match (value, a.state) {
                    (Hidden::Full, State::Full(_)) | (Hidden::Empty, State::Empty) => true,
                    (Hidden::Moved(line), State::Moved(k)) => *line == h.events[k].row,
                    _ => false,
                };
                name == label && free && occupied && hidden == Some((spelling, by)) && no_use
            }
            Line::Invalid {
                name,
                hidden,
                cause,
                owner,
                // The witness in Loans::gaps checks the date and
                // target of the conflicting operation (including
                // storage deaths, updates and call activations).
                line: _,
                through,
            } => {
                let State::Full(receipt) = a.state else {
                    bail!("missing pointer")
                };
                let reference = h
                    .shared
                    .references
                    .get(&receipt)
                    .context("missing invalid reference")?;
                let issue = reference.obstacle().context("missing cause of loss")?;
                let root = h.shared.loans[&issue].owner;
                let subject = &f.bindings[root];
                let lost = match (cause, a.invalid) {
                    // A mutable loan of p can be stopped by an address
                    // of p.x. Keep the root of the original loan. Check
                    // the selector of the first conflicting access.
                    (Why::SharedBorrow(member), Some(Loss::SharedBorrow(k)))
                    | (Why::Borrow(member), Some(Loss::Borrow(k)))
                    | (Why::Reservation(member), Some(Loss::Reservation(k))) => {
                        let Action::Borrow {
                            source,
                            access,
                            field,
                            ..
                        } = &h.events[k].action
                        else {
                            bail!("missing conflicting address")
                        };
                        source.subject(field.as_ref()).overlaps(h.shared.loans[&issue].place(),&subject.members)
                            && access.through == *through
                            && matches!((cause, access.kind),
                                (Why::SharedBorrow(_), BorrowKind::Shared)
                                | (Why::Borrow(_), BorrowKind::Mutable)
                                | (Why::Reservation(_), BorrowKind::Reserved))
                            && member.as_deref() == field.as_ref().map(|s| s.spelling.as_str())
                    }
                    (Why::Move(member), Some(Loss::Move(k)))
                    | (Why::Read(member), Some(Loss::Read(k))) => {
                        let token = h.events[k].action.selection().map(|(_, s)| s);
                        let (source,indirect)=match h.events[k].action{
                            Action::Read{source,..}=>(source,false),
                            Action::Load{source,..}=>(source,true),
                            _=>bail!("missing read or move")
                        };
                        member.as_deref() == token.map(|s| s.spelling.as_str())
                            && *through==indirect && source.subject(token).overlaps(h.shared.loans[&issue].place(),&subject.members)
                    }
                    (Why::Assignment(member), Some(Loss::Replace(k)))
                    | (Why::Update(member), Some(Loss::Update(k))) => {
                        let (_, target, write) = contract.assignment(h, k)?;
                        let op = &h.events[write].action;
                        let sel = op.destination_field();
                        target.subject(sel).overlaps(h.shared.loans[&issue].place(),&subject.members)
                            && *through == matches!(op, Action::Store { .. })
                            && member.as_deref() == sel.map(|s| s.spelling.as_str())
                    }
                    (Why::Activation { field, .. }, Some(Loss::Activation(k))) => {
                        h.shared.arguments.iter().any(|(&id, operand)| operand.call == k
                            && matches!(&h.events[id].action, Action::Borrow { source, access, field: selected, .. }
                                if access.kind == BorrowKind::Reserved && access.through == *through
                                && source.subject(selected.as_ref()).overlaps(h.shared.loans[&issue].place(),&subject.members)
                                && field.as_deref() == selected.as_ref().map(|f| f.spelling.as_str())))
                    }
                    (Why::End, Some(Loss::Close(_))) => true,
                    _ => false,
                };
                name == label
                    && owner == &subject.label
                    && selected(hidden)
                    && lost
                    && no_use
                    && a.demands.is_empty()
            }
            Line::Borrowed {
                owner,
                restriction,
                until,
                several,
                hidden,
                holders,
            } => {
                // The same holder has exactly one last use through
                // all descendants. A different group can have a later one.
                let last = a
                    .demands
                    .iter()
                    .map(|d| h.through_use[&d.by])
                    .max()
                    .context("no holder for borrow date")?;
                let many = a.demands.iter().any(|d| d.issue != a.demands[0].issue);
                // One name per declaration or waiting call. Equal
                // spellings of different calls still count separately.
                let mut waiting = BTreeSet::new();
                let mut count = 0;
                for d in &a.demands {
                    let Action::Borrow { access, .. } = h.events[d.issue].action else {
                        bail!("missing borrow")
                    };
                    ensure!(
                        restriction.through == access.through,
                        "wrong borrowed place"
                    );
                    count += match d.by {
                        Holder::Named { .. } => 1,
                        Holder::Argument { call, .. } => usize::from(waiting.insert(call)),
                        Holder::Storage { .. } => bail!("storage as holder"),
                    };
                }
                let named = holders.len()
                    + restriction
                        .mutable
                        .as_ref()
                        .map_or(0, |(names, _)| names.len());
                ensure!(count == named, "missing or extra holder");
                let active = matches!(restriction.mutable, Some((_, BorrowKind::Mutable)));
                let permission = if hidden.is_some() {
                    no_use
                } else if p.field.is_none() && matches!(b.ty, Kind::Mutable(_)) {
                    (restriction.through || !a.assign)
                        && a.through
                            == Some(Through {
                                read: !active,
                                write: false,
                            })
                        && a.take == Some(false)
                } else {
                    !restriction.through && !a.assign && if active { no_use } else { available }
                };
                owner == label
                    && selected(hidden)
                    && full
                    && permission
                    && !a.exclusive
                    && a.take != Some(true)
                    && a.invalid.is_none()
                    && *several == many
                    && *until == h.events[last].row
            }
        };
        ensure!(valid, "sentence contradicts the answer");
        Ok(())
    }
}
