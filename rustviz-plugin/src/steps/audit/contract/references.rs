//! A result arrow has one supplier. Check the lifetime requirements
//! separately, by the operand at each selected position in replay.
use super::*;
mod claims;
use crate::steps::words::{BorrowDate, CallInput, Continuation, Ground, Receipt, ResultForm};

impl Contract {
    // Recover the disposition by looking for the consumer. The calls
    // used as destinations need names before their inputs are checked.
    pub(super) fn references(
        &mut self,
        file: &File,
        grid: &Grid,
        f: &Function,
        h: &Facts<'_>,
    ) -> Result<()> {
        let mut uses = BTreeMap::new();
        for (i, e) in h.events.iter().enumerate() {
            match &e.action {
                Action::Write {
                    target,
                    input: Input::From(k),
                    ..
                } => {
                    uses.insert(
                        *k,
                        (
                            if scalar(&f.bindings[target.slot].ty) {
                                Receipt::Element(f.bindings[target.slot].label.clone())
                            } else {
                                Receipt::Binding(f.bindings[target.slot].label.clone())
                            },
                            Some(target.token),
                        ),
                    );
                }
                Action::Call { path, args, .. } => {
                    let text = fragment(file, *path).context("call path")?;
                    if text.starts_with('[') && text.ends_with(']') {
                        self.subscripts.insert(i);
                    }
                    let name = callee(file, f, h, i)?;
                    self.calls.insert(i, (name.clone(), *path));
                    for input in args {
                        if let Input::From(k) = input.address(h.events) {
                            uses.insert(*k, (Receipt::Argument(name.clone()), Some(*path)));
                        }
                    }
                }
                Action::Return {
                    input: Input::From(k),
                } => {
                    uses.insert(*k, (Receipt::Caller, None));
                }
                _ => {}
            }
        }
        let shared = &h.shared;
        for (i, e) in h.events.iter().enumerate() {
            let Action::Call {
                args,
                path,
                requires,
                result,
                slice_of,
                ..
            } = &e.action
            else {
                continue;
            };
            let mutable = matches!(result, Kind::Mutable(_));
            if !reference(result) {
                ensure!(requires.is_empty(), "requirements on a ground result");
                continue;
            }
            let call = &self.calls[&i].0;
            let (to, target) = uses.remove(&i).unwrap_or((Receipt::Unused, None));
            if let Receipt::Element(_) = to {
                let Some(Action::Write {
                    target,
                    input: Input::From(k),
                    ..
                }) = h.events.get(i + 1).map(|e| &e.action)
                else {
                    bail!("missing element copy");
                };
                ensure!(
                    self.subscripts.contains(&i)
                        && *k == i
                        && target.token == f.bindings[target.slot].token
                        && matches!((result, &f.bindings[target.slot].ty),
                            (Kind::Shared(x), Kind::Value(y)) if x == y)
                        && !shared.slices.contains(&i),
                    "wrong element copy"
                );
            }
            if mutable {
                ensure!(
                    matches!(to, Receipt::Binding(_) | Receipt::Unused)
                        && slice_of.is_none()
                        && !shared.slices.contains(&i)
                        && !requires.is_empty(),
                    "wrong mutable result destination or requirements"
                );
            }
            let mut previous = None;
            let mut issues = BTreeSet::new();
            for r in requires {
                ensure!(
                    previous.is_none_or(|p| p < r.position),
                    "repeated or reordered requirement"
                );
                previous = Some(r.position);
                let operand = args.get(r.position).context("missing argument position")?;
                let k = match *operand.address(h.events) {
                    Input::Constant if !mutable => continue,
                    Input::From(k) if k < i => k,
                    _ => bail!("not a reference operand"),
                };
                if mutable {
                    ensure!(
                        matches!(h.events[k].action, Action::Borrow { access, .. }
                          if access.kind == BorrowKind::Mutable && !access.through)
                            && !shared.weakens(k),
                        "mutable result needs a direct mutable borrow"
                    );
                }
                let (origin, token) = match h.events[k].action {
                    Action::Read {
                        source,
                        receipt,
                        mode: Mode::Copy | Mode::Share,
                        ..
                    } => (
                        shared
                            .references
                            .get(&receipt)
                            .context("no reference supplier")?
                            .origin,
                        source.token,
                    ),
                    Action::Call {
                        path, ref result, ..
                    } if reference(result) => (Origin::Result(k), path),
                    Action::Borrow {
                        source,
                        access,
                        ref field,
                        ..
                    } => {
                        ensure!(
                            mutable
                                || (access.kind == BorrowKind::Shared
                                    && (!access.through
                                        || f.bindings[source.slot].ty.is_mutable_reference())),
                            "result needs a shared loan of the selected place"
                        );
                        let end = shared.ends.iter().find(|end| end.issue == k);
                        let (until, mark, finish) = if shared.returned == Some(k) {
                            ensure!(
                                end.is_none()
                                    && matches!(to, Receipt::Caller)
                                    && access.through
                                    && access.kind == BorrowKind::Shared
                                    && source.slot < f.parameters
                                    && requires.len() == 1
                                    && r.position == 0
                                    && !shared.slices.contains(&i),
                                "unexpected returned loan"
                            );
                            (BorrowDate::Return, None, None)
                        } else {
                            let end = end.context("untimed argument")?;
                            let at = end.at(&h.turns);
                            ensure!(
                                at.0 < i || !matches!(to, Receipt::Unused),
                                "discard prolonged a borrow"
                            );
                            if let Some(t) = h
                                .turns
                                .iter()
                                .find(|t| t.start > i && (t.start, t.fork.test.end) <= at)
                            {
                                let test = t.fork.test;
                                (BorrowDate::AtChoice { line: test.first }, Some(test), None)
                            } else {
                                let usage = end.last().context("missing intervening test")?;
                                let last = usage.after;
                                let (token, finish) = Self::last_tokens(file, grid, f, h, last)?;
                                (
                                    if matches!(usage.by, Holder::Replaced { .. }) {
                                        BorrowDate::Reassigned {
                                            assignment: h.events[last].row,
                                        }
                                    } else {
                                        BorrowDate::End(h.events[last].row)
                                    },
                                    Some(token),
                                    finish,
                                )
                            }
                        };
                        let continuation = Continuation {
                            slice_result: shared.slices.contains(&i),
                            to: to.clone(),
                            until,
                        };
                        let claim = Claim::CallBorrow {
                            argument: Self::borrow_input(h, i, k)?,
                            joined: false,
                            field: field.as_ref().map(|s| {
                                crate::steps::audit::selected_name(
                                    &f.bindings[source.slot].label,
                                    Some(s),
                                )
                            }),
                            access: access.named(field.is_some()),
                            as_slice: shared.slices.contains(&k),
                            call: call.clone(),
                            owner: f.bindings[source.slot].label.clone(),
                            readers: None,
                            weakened: false,
                            closes: false,
                            still: None,
                            result: Some(continuation),
                        };
                        let word = Sentence::event(k, claim, source.token)
                            .to(field.as_ref().map(|s| s.token))
                            .to(Some(*path))
                            .to(target)
                            .to(mark)
                            .to(finish.filter(|s| s.end != path.end));
                        ensure!(
                            self.extended.insert(k, word).is_none(),
                            "shared argument site"
                        );
                        (Origin::Issue(k), source.token)
                    }
                    _ => bail!("no reference supplier"),
                };
                ensure!(
                    r.site.start <= token.start && token.end <= r.site.end,
                    "wrong argument span"
                );
                for &issue in h.issues(&origin)? {
                    Self::argument(h, k, i, issue)?;
                    issues.insert(issue);
                }
            }
            ensure!(
                issues
                    .iter()
                    .eq(shared.results.get(&i).context("missing result")?),
                "incomplete result requirements"
            );
            let owners = h.result_owners(f, i)?;
            if matches!(to, Receipt::Caller) {
                ensure!(
                    owners.len() == issues.len() && issues.into_iter().eq(shared.returned),
                    "local borrow escaped"
                );
            }
            if matches!(to, Receipt::Unused) {
                self.unused.insert(i);
            }
            let form = if mutable {
                ensure!(
                    owners.len() == requires.len(),
                    "each mutable input requires its own borrowed place"
                );
                ResultForm::Mutable
            } else if let Some(slot) = *slice_of {
                let [Input::From(k)] = args[..] else {
                    bail!("not a direct receiver")
                };
                let binding = f.bindings.get(slot).context("missing String receiver")?;
                ensure!(
                    *result == Kind::STR
                        && requires.len() == 1
                        && requires[0].position == 0
                        && !shared.slices.contains(&i),
                    "wrong slice interface"
                );
                let view = match h.events[k].action {
                    Action::Borrow { source, access, .. } => {
                        ensure!(
                            source.slot == slot
                                && access.kind == BorrowKind::Shared
                                && binding.ty
                                    == if access.through {
                                        Kind::Mutable(Ground::String)
                                    } else {
                                        Kind::STRING
                                    }
                                && shared.results[&i] == [k]
                                && owners
                                    == [crate::steps::audit::borrowed_name(
                                        &binding.label,
                                        access.through
                                    )],
                            "not the borrowed String"
                        );
                        if access.through {
                            ResultForm::Through(binding.label.clone())
                        } else {
                            ResultForm::Into(binding.label.clone())
                        }
                    }
                    Action::Read {
                        source,
                        mode: Mode::Copy,
                        field: None,
                        receipt,
                    } => {
                        let origin = shared
                            .references
                            .get(&receipt)
                            .context("missing String reference")?
                            .origin;
                        ensure!(
                            source.slot == slot
                                && binding.ty == Kind::Shared(Ground::String)
                                && !shared.slices.contains(&k)
                                && h.issues(&origin)? == shared.results[&i],
                            "not the copied String reference"
                        );
                        ResultForm::Through(binding.label.clone())
                    }
                    _ => bail!("missing receiver"),
                };
                if matches!(to, Receipt::Binding(_)) {
                    view
                } else {
                    ResultForm::Original
                }
            } else if shared.slices.contains(&i) {
                ensure!(
                    *result == Kind::Shared(Ground::String) && !matches!(to, Receipt::Unused),
                    "bad slice source"
                );
                ResultForm::Converted
            } else {
                ResultForm::Original
            };
            let claim = Claim::ReferenceResult {
                form,
                brackets: self.subscripts.contains(&i),
                call: call.clone(),
                to,
                owners,
                alternatives: vec![],
            };
            let mut receipt = Sentence::event(i, claim, *path).to(target);
            for r in requires {
                receipt = receipt.to(Some(r.site));
            }
            self.results.insert(i, receipt);
        }
        ensure!(
            self.results.keys().eq(shared.results.keys()),
            "result inventory"
        );
        Ok(())
    }

    // Recover the signs from the checked transfers, independently
    // of the writer's input classification. Transfer keys increase
    // in event order, then in the order of separate releases.
    pub(super) fn unused_signs(&mut self, h: &Facts<'_>) -> Result<()> {
        if self.unused.is_empty() {
            return Ok(());
        }
        let mut at = BTreeMap::new();
        for (&id, arrow) in &self.transfers {
            if let Subject::Call(i) = arrow.to {
                at.insert(i, id);
            } else if let (Subject::Call(i), Fact::Release(_)) = (arrow.from, arrow.word.fact) {
                at.entry(i).or_insert(id);
            }
        }
        // The receiving sign on each arm identifies its input.
        // Date a discarded result at the call in this case.
        for &k in &self.explained {
            if let Some(Subject::Call(call)) = self.transfers.get(&k).map(|t| &t.to) {
                at.remove(call);
            }
        }
        for sign in self.free.values() {
            at.remove(&sign.call);
        }
        let mut reads = BTreeMap::new();
        for &call in &self.unused {
            let mut result = self.results[&call].clone();
            let Some(&id) = at.get(&call) else {
                ensure!(
                    self.free
                        .insert(
                            call,
                            FreeSign {
                                call,
                                row: h.events[call].row,
                                word: result
                            }
                        )
                        .is_none(),
                    "two free signs for one call"
                );
                continue;
            };
            let transfer = self
                .transfers
                .get_mut(&id)
                .context("missing argument or end")?;
            ensure!(
                transfer.to == Subject::Call(call) || transfer.from == Subject::Call(call),
                "different call on the arrow"
            );
            result.fact = Fact::Function(call);
            ensure!(
                transfer.sign.replace(result).is_none(),
                "two results on one arrow"
            );
            if transfer.to != Subject::Call(call) {
                continue;
            }
            // use_input already checked the mode and the source.
            // Expect the extra sentence on exactly this read.
            if let Action::Read { source, .. } = h.events[id].action {
                let destination = match &mut transfer.word.claim {
                    Claim::Copy(_, to) | Claim::Move(_, to) | Claim::SliceRead(_, to) => to,
                    _ => bail!("missing argument read"),
                };
                let name = &self.calls[&call].0;
                ensure!(
                    matches!(destination, To::Named(s) if s == name),
                    "wrong input destination"
                );
                *destination = To::DiscardingCall(name.clone());
                reads.insert((source.slot, id), transfer.word.claim.clone());
            }
        }
        // One pass over the columns even if a single reference
        // supplies a long sequence of calls.
        for (slot, column) in self.columns.iter_mut().enumerate() {
            for change in &mut column.changes {
                if let Some(claim) = reads.remove(&(slot, change.order)) {
                    let [word] = change.words.as_mut_slice() else {
                        bail!("extra statement at an input");
                    };
                    ensure!(word.fact == Fact::Event(change.order), "wrong argument dot");
                    word.claim = claim;
                }
            }
        }
        ensure!(reads.is_empty(), "missing argument dot");
        Ok(())
    }

    pub(super) fn via(&self, origin: Origin, links: &mut Vec<Site>) -> Result<Option<String>> {
        if let Origin::Result(id) = origin {
            ensure!(self.results.contains_key(&id), "missing supplier");
            let (call, path) = &self.calls[&id];
            links.push(*path);
            Ok(Some(call.clone()))
        } else {
            Ok(None)
        }
    }

    fn argument(h: &Facts<'_>, id: Id, call: Id, issue: Id) -> Result<Site> {
        let saved = h
            .shared
            .arguments
            .get(&id)
            .context("missing saved argument")?;
        ensure!(
            saved.call == call && saved.issues.contains(&issue),
            "wrong pending argument"
        );
        Ok(match h.events[id].action {
            Action::Borrow { source, .. } if id == issue => source.token,
            Action::Borrow {
                source, receipt, ..
            } if matches!(
                h.events[call].action,
                Action::Call {
                    format: Some(_),
                    ..
                }
            ) && h.shared.references.get(&receipt).is_some_and(|r| {
                r.slot == source.slot && h.issues(&r.origin).is_ok_and(|ids| ids.contains(&issue))
            }) =>
            {
                source.token
            }
            Action::Read {
                source,
                mode: Mode::Copy | Mode::Share,
                receipt,
                ..
            } if h
                .issues(&h.shared.references[&receipt].origin)?
                .contains(&issue) =>
            {
                source.token
            }
            Action::Call { path, .. }
                if h.shared
                    .results
                    .get(&id)
                    .is_some_and(|ks| ks.contains(&issue)) =>
            {
                path
            }
            _ => bail!("wrong argument origin"),
        })
    }

    // Positions here start at one in the full operand list. Keep
    // those positions intact when ordering the returns.
    pub(super) fn written_input(h: &Facts<'_>, call: Id, position: usize) -> CallInput {
        match h.method_arity.get(&call) {
            None => CallInput::Number(position),
            Some(_) if position == 1 => CallInput::Receiver,
            Some(1) => CallInput::OnlyArgument,
            Some(_) => CallInput::Number(position - 1),
        }
    }

    // Opposite direction from the renderer. Start at the saved
    // direct issues for this call, then locate the written input.
    pub(super) fn borrow_input(h: &Facts<'_>, call: Id, id: Id) -> Result<Option<CallInput>> {
        let (source, access, member) = match h.events[id].action {
            Action::Borrow {
                source,
                access,
                ref field,
                ..
            } => (source, access, field.as_ref().map(|f| f.index)),
            Action::Read {
                mode: Mode::Share,
                field: Some(_),
                ..
            } => return Ok(None),
            _ => bail!("missing borrowed argument"),
        };
        let Action::Call { ref format, .. } = h.events[call].action else {
            bail!("missing destination")
        };
        if format.is_some() || access.kind != BorrowKind::Shared {
            return Ok(None);
        }
        let another = h.shared.arguments.iter().any(|(&k, saved)| {
            k != id
                && saved.call == call
                && saved.issues.first() == Some(&k)
                && matches!(h.events[k].action, Action::Borrow { source: p, access: b, ref field,.. }
                if p.slot == source.slot && b == access && field.as_ref().map(|s|s.index)==member)
        });
        if !another {
            return Ok(None);
        }
        Ok(Some(Self::written_input(
            h,
            call,
            Self::input_number(h, call, id)?,
        )))
    }

    pub(super) fn input_number(h: &Facts<'_>, call: Id, id: Id) -> Result<usize> {
        let Action::Call { ref args, .. } = h.events[call].action else {
            bail!("expected an argument list")
        };
        let mut positions = args.iter().enumerate().filter_map(|(i, input)| {
            (*input.address(h.events) == Input::From(id)).then_some(i + 1)
        });
        let number = positions.next().context("no position for this borrow")?;
        ensure!(positions.next().is_none(), "repeated direct operand");
        Ok(number)
    }

    // Recover the complete use from the operation and the checked
    // input of its receipt. A declaration can receive the value
    // before that initializer has finished.
    pub(super) fn last_tokens(
        file: &File,
        grid: &Grid,
        f: &Function,
        h: &Facts<'_>,
        k: Id,
    ) -> Result<(Site, Option<Site>)> {
        let token = match h.events[k].action {
            Action::Inspect { slot, .. } => f.bindings[slot].token,
            Action::Retire { slot } => grid.ending(f.bindings[slot].scope)?,
            Action::Read { source, .. }
            | Action::Load { source, .. }
            | Action::Mention { source, .. } => source.date(),
            Action::Write { target, .. }
            | Action::Store { target, .. }
            | Action::DropThrough { target, .. } => target.token,
            Action::Complete { call } => match h.events[call].action {
                Action::Call { path, .. } if call > k => path,
                _ => bail!("missing call"),
            },
            _ => bail!("no visible witness for the loan end"),
        };
        let finish = match h.events[k].action {
            Action::Load {
                base_end,
                source,
                implicit: false,
                ..
            } if token.last != h.events[k].row => {
                let base = file
                    .range(token.start, base_end)
                    .context("missing pointer")?;
                let close = grid.ending(base)?;
                if let Some(rhs) = f.bindings[source.slot]
                    .subject
                    .filter(|_| source.receiver.is_none())
                {
                    ensure!(
                        rhs.end == base_end && grid.ending(rhs)? == close,
                        "wrong end of inspected reference"
                    );
                } else {
                    ensure!(
                        fragment(file, close) == Some(")"),
                        "missing close of pointer"
                    );
                }
                Some(close)
            }
            Action::Inspect { .. } | Action::Store { .. } | Action::Write { .. } => {
                let rhs = h.operand(k)?;
                ensure!(rhs.last == h.events[k].row, "last use on the wrong row");
                (rhs.last != token.last)
                    .then(|| grid.ending(rhs))
                    .transpose()?
            }
            _ => None,
        };
        Ok((token, finish))
    }
}
