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
            } else if matches!(&self.basis.events[k].action,Action::Compute{result,..} if reference(result))
            {
                ensure!(
                    elements::copy(self.basis.f, self.basis.events, k)?.is_some()
                        && self.result.readings.insert(k, user).is_none(),
                    "invalid or reused element read"
                );
            }
        }
        Ok(())
    }

    pub(super) fn deliver(&mut self, source: Option<Id>, user: Id) -> Result<()> {
        let input = match &self.basis.events[user].action {
            Action::Write { input, .. } | Action::Return { input } => input,
            _ => bail!("not a reference destination"),
        };
        ensure!(
            *input == source.map_or(Input::Constant, Input::From),
            "different reference supplier"
        );
        self.recipient(source, Some(user))
    }

    pub(super) fn application(&mut self, e: &Expr) -> Result<Id> {
        let Form::Call {
            path,
            definition,
            parameters,
            views,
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
            .get(&path.start)
            .context("unresolved call occurrence")?;
        ensure!(
            site.path == *path && site.name == *definition,
            "call with another definition"
        );
        ensure!(
            views.keys().all(|&n| n < args.len()) && (text.is_none() || views.is_empty()),
            "conversion without an operand"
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
                args.len() == site.operands.len()
                    && args.iter().enumerate().all(|(n, a)| {
                        let x = if let Form::Slice(v) = &a.form {
                            v.as_ref()
                        } else {
                            a
                        };
                        if let Form::Lend { value, .. } = &x.form {
                            value.site == site.owners[n]
                                && (a.site == value.site
                                    || a.site == site.operands[n]
                                    || a.site == site.addresses[n])
                        } else if matches!(views.get(&n), Some(history::View::SavedPointer)) {
                            a.site == site.addresses[n]
                        } else {
                            a.site == site.operands[n]
                        }
                    }),
                "wrong actual operands of {} at {}",
                site.name,
                path.first
            );
            for (n, a) in args.iter().enumerate() {
                let first = self.result.turns.len();
                let k = self.operand(a)?;
                // Record ownership of each switch before crossing
                // into the next actual argument. This includes tests
                // which never supply an address or a saved value.
                let operand = site.operands[n];
                for t in &self.result.turns[first..] {
                    let extent = t.fork.extent;
                    ensure!(
                        operand.start <= extent.start && extent.end <= operand.end,
                        "choice outside its argument"
                    );
                }
                inputs.push(self.input(k));
                self.view(a, views.get(&n), &inputs[n])?;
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
                source = match &receiver.form {
                    Form::Borrow {
                        source,
                        access,
                        forward: None,
                    } if access.kind == crate::steps::words::BorrowKind::Shared
                        && self.basis.f.bindings[source.slot].ty
                            == if access.through {
                                Kind::Mutable(Ground::String)
                            } else {
                                Kind::STRING
                            } =>
                    {
                        Some(source.slot)
                    }
                    Form::Read(p) | Form::Share(p)
                        if self.basis.f.bindings[p.slot].ty == receiver.ty =>
                    {
                        Some(p.slot)
                    }
                    Form::Calculate {
                        op: history::Operator::CopyElement,
                        ..
                    } => None,
                    _ => bail!("no binding behind slice"),
                };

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
        let borrowed = args.iter().any(|a| a.ty.has_lifetimes());
        if borrowed {
            self.need(At::Complete)?;
        }
        let k = self.checked_call(e, *path, definition, borrowed)?;
        for input in &inputs {
            if let Input::From(i) = *input.address(self.basis.events) {
                self.recipient(Some(i), Some(k))?;
            }
        }
        let Action::Call {
            definition: callee,
            views: claimed,
            parameters: groups,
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
            callee == definition && *actual == inputs && views == claimed && parameters == groups,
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

    pub(super) fn projected(
        &mut self,
        source: written::Place,
        field: &history::ProjectedField,
    ) -> Result<Id> {
        let k = self.need(At::Read(source))?;
        let (slot, base, member) = self
            .program
            .fields
            .get(&field.token.start)
            .context("no such field occurrence")?;
        ensure!(
            source.slot == *slot
                && *slot < self.basis.f.parameters
                && source.token == *base
                && member == field
                && matches!(&self.basis.events[k].action,Action::Read{mode:Mode::Field(used),..} if used==field),
            "wrong field or parameter"
        );
        Ok(k)
    }
}
