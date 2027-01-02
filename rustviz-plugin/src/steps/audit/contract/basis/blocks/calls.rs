//! Check each application against a declaration. Each operand has
//! its own extent, even if two names denote the same loan or two
//! literals lead to no borrowing at all. Only after this check may
//! the rest of the contract use the argument and requirement lists.
use super::*;
use declarations::Callee;

impl Scan<'_> {
    // Follow the syntax outwards. The enclosing expression, not
    // the presence of any loans, determines the recipient.
    pub(super) fn recipient(&mut self, producer: Option<Id>, user: Option<Id>) -> Result<()> {
        if let Some(k) = producer {
            if matches!(&self.basis.events[k].action,Action::Call{result,..} if reference(result)) {
                ensure!(
                    self.result.recipients.insert(k, user).is_none(),
                    "second use of one call"
                );
            }
        }
        Ok(())
    }

    // Recover the type after adjustment at every reference destination.
    // Save has its own type, so do this before replacing a supplier by
    // a Save. An implicit &String -> &str changes neither the call's
    // signature nor the type of the place that supplied the address.
    pub(super) fn reference_input(&self, source: Option<Id>, expected: &Kind) -> Result<()> {
        let Some(k) = source else {
            ensure!(*expected == Kind::STR, "wrong reference literal");
            return Ok(());
        };
        let f = self.basis.f;
        // The listing check types the projection in its own context.
        // Here follow that exact member to the delivered address.
        let projected = |slot: Slot, field: &history::Selection| -> Result<Ground> {
            let member = f
                .bindings
                .get(slot)
                .and_then(|b| b.members.get(field.index))
                .context("missing projected member")?;
            let Kind::Value(ground) = &field.ty else {
                bail!("reference stored in a field")
            };
            ensure!(
                member.transfer.is_some()
                    && member.path == field.path
                    && member.definition == field.definition
                    && member.visible,
                "wrong projected address"
            );
            Ok(ground.clone())
        };
        let raw = match &self.basis.events[k].action {
            Action::Read {
                source,
                mode: Mode::Share,
                field: Some(field),
                ..
            } => {
                ensure!(
                    matches!(f.bindings[source.slot].ty, Kind::Shared(_)),
                    "expected a shared pointer"
                );
                Kind::Shared(projected(source.slot, field)?)
            }
            Action::Read {
                source,
                field: None,
                ..
            } => f.bindings[source.slot].ty.clone(),
            Action::Call { result, .. } => result.clone(),
            Action::Borrow {
                source,
                access,
                field,
                ..
            } => {
                let place = if let Some(b) = f.bindings.get(source.slot) {
                    &b.ty
                } else {
                    ensure!(self.temporary.is_some(), "missing borrowed temporary");
                    &Kind::STRING
                };
                let base = match (place, access.through) {
                    (Kind::Value(g), false) | (Kind::Mutable(g), true) => g,
                    _ => bail!("wrong place for reference"),
                };
                let ground = match field {
                    Some(s) => projected(source.slot, s)?,
                    None => base.clone(),
                };
                let last = self
                    .result
                    .forwarded
                    .get(&k)
                    .and_then(|steps| steps.last())
                    .map_or(access.kind, |s| s.kind);
                if last == BorrowKind::Shared {
                    Kind::Shared(ground)
                } else {
                    Kind::Mutable(ground)
                }
            }
            _ => bail!("not a reference supplier"),
        };
        let given = if self.result.slices.contains(&k) {
            ensure!(
                raw == Kind::Shared(Ground::String),
                "conversion of another type"
            );
            Kind::STR
        } else {
            raw
        };
        ensure!(given == *expected, "wrong delivered reference type");
        Ok(())
    }

    pub(super) fn deliver(&mut self, source: Option<Id>, user: Id) -> Result<()> {
        let (input, ty) = match &self.basis.events[user].action {
            Action::Write { input, target, .. } => (input, &self.basis.f.bindings[target.slot].ty),
            Action::Return { input } => (input, &self.basis.f.result),
            _ => bail!("not a reference destination"),
        };
        ensure!(
            *input == source.map_or(Input::Constant, Input::From),
            "different reference supplier"
        );
        if reference(ty) {
            self.reference_input(source, ty)?;
        }
        self.recipient(source, Some(user))
    }

    pub(super) fn application(&mut self, e: &Expr) -> Result<Id> {
        let Form::Call {
            path,
            definition,
            args,
            slice_of,
            range,
            selected,
            text,
        } = &e.form
        else {
            bail!("expected call")
        };
        let site = self
            .program
            .calls
            .get(&path.bounds())
            .context("unresolved call occurrence")?;
        ensure!(
            site.path == *path && site.name == *definition,
            "call with another definition"
        );
        let mut inputs = Vec::new();
        if let Some(literal) = text {
            ensure!(
                matches!(site.target, Callee::Value)
                    && args.is_empty()
                    && matches!(site.operands.as_slice(),[a] if a.start<=literal.start && literal.end<=a.end),
                "wrong text operand"
            );
            inputs.push(Input::Constant);
        } else {
            ensure!(
                args.iter()
                    .map(|e| e.site)
                    .eq(site.operands.iter().copied()),
                "wrong actual operands"
            );
            for a in args {
                let k = self.operand(a)?;
                inputs.push(self.input(k));
            }
        }
        let mut source = None;
        let due: &[usize] = match site.target {
            Callee::Local(id) => self
                .program
                .selected
                .get(&id.index.as_u32())
                .context("unknown local definition")?,
            Callee::StringView => {
                let [receiver] = args.as_slice() else {
                    bail!("wrong String receiver")
                };
                ensure!(
                    e.ty == Kind::STR && receiver.ty == Kind::Shared(Ground::String),
                    "wrong slice conversion"
                );
                let slot = match &receiver.form {
                    Form::Borrow {
                        source,
                        access,
                        forward: None,
                        field: None,
                    } if access.kind == crate::steps::words::BorrowKind::Shared
                        && self.basis.f.bindings[source.slot].ty
                            == if access.through {
                                Kind::Mutable(Ground::String)
                            } else {
                                Kind::STRING
                            } =>
                    {
                        source.slot
                    }
                    Form::Read {
                        source: p,
                        field: None,
                    }
                    | Form::Share {
                        source: p,
                        field: None,
                    } if self.basis.f.bindings[p.slot].ty == receiver.ty => p.slot,
                    _ => bail!("no binding behind slice"),
                };
                source = Some(slot);
                &[0]
            }
            Callee::Trim | Callee::Index(_) => &[0],
            Callee::Value => &[],
        };
        let key = match site.target {
            Callee::Index(shape) => shape,
            _ => None,
        };
        ensure!(*range == key, "wrong range in written call");
        ensure!(
            selected == due && *slice_of == source,
            "wrong written requirement or String receiver"
        );
        let mut obligations = vec![];
        for &position in due {
            let a = args.get(position).context("absent required argument")?;
            ensure!(
                reference(&a.ty) && reference(&e.ty),
                "nonreference in lifetime relation"
            );
            obligations.push(history::RequiredInput {
                position,
                site: site.operands[position],
            });
        }
        if args.iter().any(|a| reference(&a.ty)) {
            self.need(At::Complete)?;
        }
        let k = self.need(At::Call(*path))?;
        // The occurrence and operands are from the compiler. Only a
        // dot call has a prefix operand before the name. Brackets
        // have no written argument list. An associated function
        // named by a path puts even self inside its parentheses.
        if !matches!(site.target, Callee::Index(_))
            && site.operands.first().is_some_and(|a| a.end <= path.start)
        {
            ensure!(
                site.operands[1..].iter().all(|a| path.end <= a.start),
                "argument before method"
            );
            self.result.method_arity.insert(k, site.operands.len() - 1);
        }
        for input in &inputs {
            if let Input::From(i) = *input.address(self.basis.events) {
                self.recipient(Some(i), Some(k))?;
            }
        }
        let Action::Call {
            definition: callee,
            args: actual,
            result,
            requires,
            slice_of: base,
            range: actual_range,
            format: None,
            ..
        } = &self.basis.events[k].action
        else {
            bail!("wrong call kind")
        };
        ensure!(
            callee == definition && *actual == inputs,
            "wrong call or operand producer"
        );
        ensure!(*actual_range == key, "wrong range operand");
        ensure!(*result == e.ty, "wrong contents delivered by call");
        ensure!(
            *requires == obligations && *base == source,
            "wrong required input, occurrence or String receiver"
        );
        Ok(k)
    }
}
