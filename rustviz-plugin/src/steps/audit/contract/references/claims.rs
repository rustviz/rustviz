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
    builds: &'a BTreeMap<Id, Diamond>,
    columns: &'a [Column],
    transfers: &'a BTreeMap<Id, Transfer>,
    reader_sites: &'a BTreeMap<Id, Vec<Site>>,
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
            (Receipt::Part, Some(Action::Build { shape, fields, .. }))
                if fields
                    .iter()
                    .any(|c| matches!(c.element,history::Element::Produced(j) if *Input::From(j).address(self.h.events)==Input::From(k))) =>
            {
                Ok(Some(shape.head))
            }
            (Receipt::Argument(name), Some(Action::Call { path, .. }))
                if *name == self.name(user.context("missing consumer")?)? =>
            {
                Ok(Some(*path))
            }
            (Receipt::Element(_), Some(_)) => {
                let (call, target) =
                    elements::copy(self.f, self.h.events, user.context("missing copy")?)?
                        .context("wrong copy consumer")?;
                let (expected, link) =
                    self.h.element_receipt(self.file, self.f, call, target)?;
                ensure!(call == k && *to == expected, "wrong copied element");
                Ok(link)
            }
            (Receipt::Binding(x), Some(Action::Write { target, .. })) => {
                let b = &self.f.bindings[target.slot];
                ensure!(
                    *x == b.label && reference(&b.ty),
                    "wrong reference or element recipient"
                );
                Ok(Some(target.token))
            }
            _ => bail!("wrong result destination"),
        }
    }

    fn result(&self, k: Id, word: &Sentence) -> Result<()> {
        let contribution = matches!(word.claim, Claim::Contribute { .. });
        let contribution_to;
        let (to, form, call, owners, brackets) = match &word.claim {
            Claim::ReferenceResult {
                to,
                brackets,
                form,
                call,
                owners,
                alternatives,
            } => {
                ensure!(
                    alternatives.is_empty(),
                    "alternative at a single call occurrence"
                );
                ensure!(!matches!(to, Receipt::Part), "missing contribution");
                (to, form, call, owners, Some(*brackets))
            }
            Claim::Contribute {
                from:
                    crate::steps::words::Supply::Reference {
                        call,
                        mutable,
                        slice,
                        owners,
                        alternatives,
                        element,
                    },
                ..
            } => {
                ensure!(
                    alternatives.is_empty(),
                    "alternative at a single contribution"
                );
                let form = match (mutable, slice) {
                    (false, false) => &ResultForm::Original,
                    (true, false) => &ResultForm::Mutable,
                    (false, true) => &ResultForm::Converted,
                    _ => bail!("mutable slice result"),
                };
                contribution_to = match element {
                    Some(copy) => {
                        ensure!(
                            copy.use_as == crate::steps::words::ElementUse::Part,
                            "element supplied to another destination"
                        );
                        Receipt::Element(copy.clone())
                    }
                    None => Receipt::Part,
                };
                (&contribution_to, form, call, owners, None)
            }
            _ => bail!("missing result claim"),
        };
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
            *call == self.name(k)?
                && brackets.is_none_or(|b| b == self.file.snippet(*path).starts_with('[')),
            "wrong function returning a reference"
        );
        let target = self.target(k, to)?;
        // The operand sites have already been matched to the complete
        // HIR expressions. Do not collapse two uses of the same value.
        let inputs = requires.iter().map(|r| r.site);
        if contribution {
            let prefix = std::iter::once(*path).chain(inputs);
            ensure!(
                prefix.eq(word.sites.iter().take(1 + requires.len()).copied())
                    && word
                        .sites
                        .contains(&target.context("no enclosing constructor")?),
                "wrong contribution links"
            );
        } else {
            let sites = std::iter::once(*path).chain(target).chain(inputs);
            ensure!(sites.eq(word.sites.iter().copied()), "wrong result links");
        }
        let mut seen = BTreeSet::new();
        let mut labels = owners.iter();
        for issue in h.result_loans(k)? {
            let Action::Borrow { source, access, .. } = h.events[issue].action else {
                bail!("no borrowed owner")
            };
            if seen.insert((source.slot, access.through)) {
                ensure!(
                    labels.next()
                        == Some(&crate::steps::audit::borrowed_name(
                            &self.f.bindings[source.slot].label,
                            access.through
                        )),
                    "missing or wrong result owner"
                );
            }
        }
        ensure!(labels.next().is_none(), "extra result owner");
        let view = slice_of
            .filter(|_| matches!(to, Receipt::Binding(_)))
            .map(|s| &self.f.bindings[s]);
        let converted = h.shared.slices.contains(&k);
        let valid = match form {
            ResultForm::Mutable => matches!(result, Kind::Mutable(_)) && !h.shared.weakens(k),
            ResultForm::SharedReborrow => matches!(result, Kind::Mutable(_)) && h.shared.weakens(k),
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

    // The loan of a temporary is not a second issue against the
    // variable that supplied its value. Match it to its own column.
    fn temporary(&self, k: Id, word: &Sentence) -> Result<()> {
        let h = self.h;
        let (loan, call, back) = match &h.events[k].action {
            Action::Lend { .. } => {
                let arrow = self.transfers.get(&k).context("missing temporary input")?;
                let Subject::Call(call) = arrow.to else {
                    bail!("temporary destination")
                };
                (k, call, false)
            }
            Action::Complete { call } => {
                let Action::Call { args, .. } = &h.events[*call].action else {
                    bail!("no consumer")
                };
                let Some(Input::From(loan)) = args.first() else {
                    bail!("no receiver")
                };
                (*loan, *call, true)
            }
            _ => bail!("no loan of a temporary"),
        };
        let Action::Lend {
            value,
            access,
            site,
        } = h.events[loan].action
        else {
            bail!("wrong temporary")
        };
        let Subject::Slot(s) = self
            .transfers
            .get(&value)
            .context("missing temporary value")?
            .to
        else {
            bail!("missing owner")
        };
        let Action::Call { path, ref args, .. } = h.events[call].action else {
            bail!("no call")
        };
        let owner = &self.columns[s].label;
        let name = self.name(call)?;
        let expected = if back {
            ensure!(
                access.kind == BorrowKind::Reserved && word.sites == [path, site],
                "wrong activation"
            );
            Claim::Release {
                arguments: None,
                issued: vec![],
                access,
                owner: owner.clone(),
                why: EndCause::Call(name),
                still: None,
            }
        } else {
            ensure!(
                args.iter()
                    .any(|arg| arg.address(h.events) == &Input::From(loan))
                    && word.sites == [site, path],
                "wrong consumer"
            );
            Claim::CallBorrow {
                argument: None,
                access,
                owner: owner.clone(),
                call: name,
                as_slice: h.shared.slices.contains(&loan),
                weakened: h.weakened.contains(&loan),
                readers: None,
                still: None,
                result: None,
                separate_end: false,
                joined: false,
            }
        };
        ensure!(word.claim == expected, "wrong loan of temporary");
        Ok(())
    }

    fn argument(&self, k: Id, word: &Sentence) -> Result<()> {
        let h = self.h;
        let saved = h
            .shared
            .arguments
            .get(&k)
            .context("missing saved operand")?;
        let issues = h.shared.results.get(&saved.call);
        let Claim::CallBorrow {
            argument,
            owner,
            call,
            access,
            as_slice,
            result,
            weakened,
            separate_end: closes,
            joined,
            readers,
            still,
            ..
        } = &word.claim
        else {
            bail!("missing argument claim")
        };
        let Action::Call { path, .. } = h.events[saved.call].action else {
            bail!("missing destination call")
        };
        let Action::Borrow {
            source,
            access: kind,
            ..
        } = h.events[k].action
        else {
            bail!("not a borrow")
        };
        // A fresh issue can reach the result only through this
        // operand. Every argument must last through the call itself.
        ensure!(
            result.is_some() == issues.is_some_and(|v| v.contains(&k)),
            "wrong continuation of argument"
        );
        ensure!(
            self.columns
                .get(source.slot)
                .is_some_and(|b| *owner == b.label)
                && *call == self.name(saved.call)?
                && *argument == Contract::borrow_input(h, saved.call, k)?
                && *access == kind
                && *as_slice == h.shared.slices.contains(&k)
                && *weakened == h.weakened.contains(&k)
                && *closes == (result.is_none() && h.shared.ends.iter().any(|e|
                    e.issue==k && !matches!(e.last(),Some(history::LastUse{by:Holder::Argument{call,..},..}) if call==saved.call)
                        && !matches!(e.last(),Some(history::LastUse{by:Holder::Replaced{last:history::Requirement::Use(at),..},..}) if matches!(h.events[at].action,Action::Complete{call} if call==saved.call)))),
            "wrong borrow for call"
        );
        self.readers(k, readers)?;
        match word.fact {
            Fact::Direct(_, i) => self.ending(i, word)?,
            _ => ensure!(!joined && still.is_none(), "end without release"),
        }
        if let Some(c) = result {
            use crate::steps::words::ResultUse;
            ensure!(
                (c.delivery == ResultUse::Slice) == h.shared.slices.contains(&saved.call)
                    && (c.delivery == ResultUse::SharedReborrow) == h.shared.weakens(saved.call),
                "wrong conversion of delivered reference"
            );
            let to = self.target(saved.call, &c.to)?;
            let mut links = vec![source.token, path];
            let complete = |mut links: Vec<Site>| {
                for &site in self.reader_sites.get(&k).into_iter().flatten() {
                    if !links.contains(&site) {
                        links.push(site);
                    }
                }
                links
            };
            if h.shared.returned.contains(&k) {
                links.extend(to);
                ensure!(
                    matches!(
                        c.to,
                        Receipt::Caller | Receipt::Argument(_) | Receipt::Binding(_)
                    ) && !joined
                        && c.until == BorrowDate::Return
                        && word.sites == complete(links),
                    "wrong evidence of a returned loan"
                );
                return Ok(());
            }
            let holder = Holder::Argument {
                call: saved.call,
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
                .find(|t| t.start > saved.call && (t.start, t.fork.test.end) <= end)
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
                c.until == expected,
                "wrong adjustment or date through result"
            );
            links.extend(to);
            let finish = finish.filter(|end| end.end != path.end);
            for site in [Some(last), finish].into_iter().flatten() {
                if !links.contains(&site) {
                    links.push(site);
                }
            }
            ensure!(
                word.sites == complete(links),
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
        let supplies = history::RequiredInput::direct(requires).any(|r| {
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
                        !access.through || self.f.bindings[source.slot].ty.is_mutable_reference(),
                    Kind::Mutable(_) =>
                        access.kind != BorrowKind::Shared && !h.shared.weakens(issue),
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
                && self
                    .columns
                    .get(source.slot)
                    .is_some_and(|b| *owner == b.label)
                && *access == h.phase(kind, end.issue, after),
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
            builds: &self.builds,
            columns: &self.columns,
            transfers: &self.transfers,
            reader_sites: &self.reader_sites,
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
                (Fact::Function(k), Claim::ReferenceResult { to, .. }) => {
                    ensure!(
                        h.recipients.get(&k) == Some(&None) || matches!(to, Receipt::Element(_)),
                        "unexpected result at function sign"
                    );
                    check.result(k, word)?;
                    shown.insert(k);
                }
                (
                    Fact::Event(k),
                    Claim::CallBorrow { .. }
                    | Claim::Release {
                        arguments: None, ..
                    },
                ) if matches!(
                    h.events[k].action,
                    Action::Lend { .. } | Action::Complete { .. }
                ) =>
                {
                    check.temporary(k, word)?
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
