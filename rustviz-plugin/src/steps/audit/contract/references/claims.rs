//! The destination of a returned reference comes from the enclosing
//! expression. Even an unused result and a result with no local loans
//! owe a sentence. Check the claims actually assigned to the marks,
//! after the choice of a sign and the combination of a borrow and end.
use super::*;
use crate::steps::words::EndCause;
mod basic;
mod ends;
mod places;

struct Application<'a> {
    file: &'a File,
    grid: &'a Grid,
    f: &'a Function,
    h: &'a Facts<'a>,
    columns: &'a [Column],
    omitted: &'a BTreeSet<Slot>,
    places: &'a crate::steps::groups::Groups,
    transfers: &'a BTreeMap<Id, Transfer>,
    reads_through: &'a [Vec<usize>],
    peers: &'a [Facts<'a>],
    stores: BTreeMap<Id, Id>,
    finish: BTreeMap<Id, (Id, usize)>,
}

impl Application<'_> {
    fn name(&self, call: Id) -> Result<String> {
        callee(self.file, self.f, self.h, call)
    }

    fn target(&self, k: Id, to: &Receipt) -> Result<Option<Site>> {
        let user = self
            .h
            .recipients
            .get(&k)
            .context("no such reference result")?;
        let action = user.map(|i| &self.h.events[i].action);
        match (to, action) {
            (Receipt::Unused, None) | (Receipt::Caller, Some(Action::Return { .. })) => Ok(None),
            (Receipt::Argument(name), Some(Action::Call { path, .. }))
                if *name == self.name(user.context("missing consumer")?)? =>
            {
                Ok(Some(*path))
            }
            (Receipt::Binding(x) | Receipt::Element(x), Some(Action::Write { target, .. })) => {
                let b = &self.f.bindings[target.slot];
                ensure!(
                    *x == b.label && matches!(to, Receipt::Binding(_)) == reference(&b.ty),
                    "wrong reference or element recipient"
                );
                Ok(Some(target.token))
            }
            _ => bail!("wrong result destination"),
        }
    }

    fn result(&self, k: Id, word: &Sentence) -> Result<()> {
        let Claim::ReferenceResult {
            to,
            brackets,
            form,
            call,
            owners,
            alternatives,
        } = &word.claim
        else {
            bail!("missing result claim")
        };
        ensure!(
            alternatives.is_empty(),
            "alternative at a single call occurrence"
        );
        let Action::Call {
            path,
            result,
            requires,
            slice_of,
            ..
        } = &self.h.events[k].action
        else {
            bail!("not a call")
        };
        let h = self.h;
        ensure!(
            *call == self.name(k)? && *brackets == self.file.snippet(*path).starts_with('['),
            "wrong function returning a reference"
        );
        let target = self.target(k, to)?;
        // The operand sites have already been matched to the complete
        // HIR expressions. Do not collapse two uses of the same value.
        let sites = std::iter::once(*path)
            .chain(target)
            .chain(requires.iter().map(|r| r.site));
        ensure!(sites.eq(word.sites.iter().copied()), "wrong result links");
        ensure!(
            *owners == h.result_owners(self.f, k)?,
            "missing or wrong result owner"
        );
        let view = slice_of
            .filter(|_| matches!(to, Receipt::Binding(_)))
            .map(|s| &self.f.bindings[s]);
        let converted = h.shared.slices.contains(&k);
        let valid = match form {
            ResultForm::Mutable => matches!(result, Kind::Mutable(_)),
            ResultForm::Converted => converted,
            ResultForm::Into(x) => view.is_some_and(|b| *x == b.label && b.ty == Kind::STRING),
            ResultForm::Through(x) => view.is_some_and(|b| {
                *x == b.label
                    && matches!(
                        b.ty,
                        Kind::Shared(Ground::String) | Kind::Mutable(Ground::String)
                    )
            }),
            ResultForm::Original => {
                matches!(result, Kind::Shared(_)) && view.is_none() && !converted
            }
        };
        ensure!(valid, "wrong kind of returned reference");
        Ok(())
    }

    fn argument(&self, k: Id, word: &Sentence) -> Result<()> {
        let h = self.h;
        let arrow = self.transfers.get(&k).context("missing borrowed operand")?;
        let Subject::Call(destination) = arrow.to else {
            bail!("wrong destination of borrowed argument")
        };
        let issues = h.shared.results.get(&destination);
        let Claim::CallBorrow {
            argument,
            field,
            owner,
            call,
            access,
            as_slice,
            result,
            weakened,
            closes,
            joined,
            readers,
            still,
            ..
        } = &word.claim
        else {
            bail!("missing argument claim")
        };
        let Action::Call { path, ref args, .. } = h.events[destination].action else {
            bail!("missing destination call")
        };
        ensure!(
            args.iter().any(|a| *a.address(h.events) == Input::From(k)),
            "no matching argument"
        );
        let (source, kind, selected) = match h.events[k].action {
            Action::Borrow {
                source,
                access,
                ref field,
                ..
            } => {
                ensure!(
                    h.shared.arguments.get(&k).is_some_and(
                        |saved| saved.call == destination && saved.issues.first() == Some(&k)
                    ),
                    "missing saved operand"
                );
                (source, access, field)
            }
            Action::Read {
                source,
                mode: Mode::Share,
                field: ref sel @ Some(_),
                ..
            } => {
                ensure!(
                    h.shared
                        .arguments
                        .get(&k)
                        .is_none_or(|saved| saved.call == destination)
                        && !h.shared.loans.contains_key(&k),
                    "unexpected projected borrow"
                );
                (source, history::Access::SHARED, sel)
            }
            _ => bail!("not a borrow"),
        };
        ensure!(
            *field
                == selected
                    .as_ref()
                    .map(|s| crate::steps::audit::selected_name(owner, Some(s)))
                && selected
                    .as_ref()
                    .is_none_or(|s| word.sites.contains(&s.token)),
            "wrong projected argument"
        );
        ensure!(
            self.columns
                .get(source.slot)
                .is_some_and(|b| *owner == b.label)
                && *call == self.name(destination)?
                && *argument == Contract::borrow_input(h, destination, k)?
                && *access == kind.named(selected.is_some())
                && *as_slice == h.shared.slices.contains(&k)
                && *weakened == h.shared.weakens(k)
                && *closes
                    == h.shared.ends.iter().any(|e| e.issue == k
                        && e.last().is_some_and(
                            |u| u.after < destination && matches!(u.by, Holder::Storage { .. })
                        )),
            "wrong borrow for call"
        );
        // A fresh issue can reach the result only through this
        // operand. Every argument must last through the call itself.
        ensure!(
            result.is_some() == issues.is_some_and(|v| v.contains(&k)),
            "wrong continuation of argument"
        );
        self.readers(k, readers)?;
        match word.fact {
            Fact::Direct(_, i) => self.ending(i, word)?,
            _ => ensure!(!joined && still.is_none(), "end without release"),
        }
        if let Some(c) = result {
            let to = self.target(destination, &c.to)?;
            if matches!(c.to, Receipt::Caller) {
                ensure!(
                    to.is_none()
                        && !c.slice_result
                        && !joined
                        && h.shared.returned == Some(k)
                        && c.until == BorrowDate::Return
                        && word.sites == [source.token, path],
                    "wrong evidence of a returned loan"
                );
                return Ok(());
            }
            let holder = Holder::Argument {
                call: destination,
                operand: k,
            };
            let mut end = *h
                .through_use
                .get(&(k, holder))
                .context("missing end through result")?;
            // Check the first test for which this operand is still
            // required, from the independently dated uses of the result.
            // A reassignment can end the restriction through a name
            // before the final use of the result itself.
            let mut reset = false;
            if kind.through {
                for (i, e) in h.events.iter().enumerate().skip(k + 1) {
                    if (i, usize::MAX) > end {
                        break;
                    }
                    match e.action {
                        Action::Write { target, .. } if target.slot == source.slot => {
                            end = (i, usize::MAX);
                            reset = true;
                            break;
                        }
                        Action::Retire { slot } if slot == source.slot => {
                            end = (i, usize::MAX);
                            break;
                        }
                        _ => (),
                    }
                }
            }
            let test = h
                .turns
                .iter()
                .find(|t| t.start > destination && (t.start, t.fork.test.end) <= end)
                .map(|t| t.fork.test);
            let (expected, last, finish) = match test {
                Some(site) => (BorrowDate::AtChoice { line: site.first }, site, None),
                None => {
                    ensure!(end.1 == usize::MAX, "result borrow lost on entry");
                    let (last, finish) =
                        Contract::last_tokens(self.file, self.grid, self.f, h, end.0)?;
                    (
                        if reset {
                            BorrowDate::Reassigned {
                                assignment: h.date(end)?.0,
                            }
                        } else {
                            BorrowDate::End(h.date(end)?.0)
                        },
                        last,
                        finish,
                    )
                }
            };
            ensure!(
                c.slice_result == h.shared.slices.contains(&destination) && c.until == expected,
                "wrong adjustment or date through result"
            );
            let mut links = vec![source.token];
            links.extend(selected.as_ref().map(|s| s.token));
            links.push(path);
            links.extend(to);
            let finish = finish.filter(|end| end.end != path.end);
            for site in [Some(last), finish].into_iter().flatten() {
                if !links.contains(&site) {
                    links.push(site);
                }
            }
            ensure!(
                word.sites == links,
                "wrong evidence of last use through result"
            );
        }
        Ok(())
    }

    // Being kept until a call returns does not by itself make a
    // loan a supplier of its result. Check the required inputs
    // and the type also when the end is part of the borrow sign.
    fn discarded(&self, call: Id, issue: Id) -> Result<bool> {
        let h = self.h;
        if h.recipients.get(&call) != Some(&None) {
            return Ok(false);
        }
        let Action::Call {
            ref result,
            ref args,
            ref requires,
            ..
        } = h.events[call].action
        else {
            bail!("no returning call")
        };
        let supplies = requires.iter().any(|r| {
            let Input::From(k) = *args[r.position].address(h.events) else {
                return false;
            };
            h.shared
                .arguments
                .get(&k)
                .is_some_and(|a| a.call == call && a.issues.contains(&issue))
        });
        ensure!(
            supplies
                == h.shared
                    .results
                    .get(&call)
                    .context("missing discarded result")?
                    .contains(&issue),
            "wrong supplier of discarded result"
        );
        if supplies {
            let Action::Borrow { source, access, .. } = h.events[issue].action else {
                bail!("missing input loan")
            };
            ensure!(
                match result {
                    Kind::Shared(_) =>
                        access.kind == BorrowKind::Shared
                            && (!access.through
                                || self.f.bindings[source.slot].ty.is_mutable_reference()),
                    Kind::Mutable(_) =>
                        access.kind == BorrowKind::Mutable
                            && !access.through
                            && !h.shared.weakens(issue),
                    _ => false,
                },
                "wrong borrow for discarded reference"
            );
        }
        Ok(supplies)
    }

    fn release(&self, i: usize, claim: &Claim) -> Result<()> {
        let h = self.h;
        let end = h.shared.ends.get(i).context("no such release")?;
        let Some(history::LastUse {
            by: Holder::Argument { call, .. },
            after,
        }) = end.last()
        else {
            bail!("no call behind end")
        };

        let Action::Borrow {
            source,
            access: kind,
            ..
        } = h.events[end.issue].action
        else {
            bail!("missing borrowed argument")
        };
        let Claim::Release {
            owner, access, why, ..
        } = claim
        else {
            bail!("missing release by call")
        };
        let (name, unused) = match why {
            EndCause::Call(name) => (name, false),
            EndCause::Unused(name) => (name, true),
            _ => bail!("missing call behind release"),
        };

        ensure!(
            matches!(h.events[after].action,Action::Complete{call:k} if k==call)
                && *name == self.name(call)?
                && self.columns.get(source.slot).is_some_and(|b| *owner
                    == crate::steps::audit::selected_name(
                        &b.label,
                        h.events[end.issue].action.selection().map(|(_, s)| s)
                    ))
                && *access == kind.named(h.events[end.issue].action.selection().is_some()),
            "wrong release by call"
        );
        ensure!(
            unused == self.discarded(call, end.issue)?,
            "wrong reason for release"
        );
        Ok(())
    }
}

impl Contract {
    pub(in crate::steps::audit) fn check_sentences(
        &self,
        file: &File,
        grid: &Grid,
        f: &Function,
        h: &Facts<'_>,
        reads_through: &[Vec<usize>],
        peers: &[Facts<'_>],
    ) -> Result<()> {
        let check = Application {
            file,
            grid,
            f,
            h,
            columns: &self.columns,
            omitted: &self.omitted,
            places: &self.places,
            transfers: &self.transfers,
            reads_through,
            peers,
            stores: h
                .events
                .iter()
                .enumerate()
                .filter_map(|(i, e)| match e.action {
                    Action::Store {
                        input: Input::From(k),
                        ..
                    } => Some((k, i)),
                    _ => None,
                })
                .collect(),
            finish: h
                .shared
                .ends
                .iter()
                .map(|e| (e.issue, completion(h, e)))
                .collect(),
        };
        let mut shown = BTreeSet::new();
        let words = self
            .transfers
            .values()
            .flat_map(|t| std::iter::once(&t.word).chain(&t.sign))
            .chain(self.free.values().map(|s| &s.word))
            .chain(
                self.columns
                    .iter()
                    .filter_map(|c| c.scope.as_ref().map(|(_, s)| s)),
            )
            .chain(
                self.columns
                    .iter()
                    .flat_map(|c| &c.changes)
                    .flat_map(|c| &c.words),
            );
        for word in words {
            check.basic(word)?;
            check.indirect(word)?;
            match (word.fact, &word.claim) {
                (Fact::Event(k), _) if h.recipients.contains_key(&k) => {
                    check.result(k, word)?;
                    shown.insert(k);
                }
                (Fact::Function(k), Claim::ReferenceResult { .. }) => {
                    ensure!(
                        h.recipients.get(&k) == Some(&None),
                        "unexpected result at function sign"
                    );
                    check.result(k, word)?;
                    shown.insert(k);
                }
                (Fact::Event(k) | Fact::Direct(k, _), claim)
                    if matches!(word.fact, Fact::Direct(..))
                        || matches!(claim, Claim::CallBorrow { .. })
                        || h.shared.loans.contains_key(&k)
                            && h.shared
                                .arguments
                                .get(&k)
                                .is_some_and(|a| h.recipients.contains_key(&a.call)) =>
                {
                    check.argument(k, word)?;
                }
                (Fact::Release(i), _) => check.ending(i, word)?,
                (
                    _,
                    Claim::ReferenceResult { .. }
                    | Claim::CallBorrow { .. }
                    | Claim::Release { .. },
                ) => bail!("wrong fact for call"),
                _ => {}
            }
        }
        ensure!(
            shown.iter().eq(h.recipients.keys()),
            "missing result sentence"
        );
        Ok(())
    }
}
