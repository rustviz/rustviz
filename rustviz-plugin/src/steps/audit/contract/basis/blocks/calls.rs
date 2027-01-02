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
            } else if elements::reference(&self.basis.events[k].action) {
                ensure!(
                    elements::copy(self.basis.f, self.basis.events, k)?.is_some()
                        && self.result.readings.insert(k, user).is_none(),
                    "invalid or reused element read"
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
            ensure!(expected.literal_address(), "wrong reference literal");
            return Ok(());
        };
        let f = self.basis.f;
        let raw = match &self.basis.events[k].action {
            Action::Read {
                mode: Mode::Field(field),
                ..
            } => {
                // The field occurrence and parameter are checked in
                // projected. Use the type before any result adjustment.
                let e = f.body.result().context("field outside a return")?;
                let raw = match &e.form {
                    Form::Slice(inner) => &**inner,
                    _ => e,
                };
                ensure!(
                    matches!(&raw.form, Form::FieldAddress { field: actual, .. } if actual == field),
                    "wrong projected field"
                );
                raw.ty.clone()
            }
            Action::Read { source, .. } => f.bindings[source.slot].ty.clone(),
            Action::Call {
                result: Kind::Mutable(target),
                ..
            } if self.result.forwarded.get(&k).is_some_and(|steps| {
                steps
                    .last()
                    .is_some_and(|step| step.kind == BorrowKind::Shared)
            }) =>
            {
                Kind::Shared(target.clone())
            }
            Action::Call { result, .. } => result.clone(),
            Action::Compute {
                operator: history::Operator::Literal,
                result: Kind::STR,
                args,
                ..
            } if args.as_slice() == [Input::Constant] => Kind::STR,
            action @ Action::Compute { result, .. } if elements::reference(action) => {
                result.clone()
            }
            Action::Lend { value, access, .. } => {
                let (Action::Call {
                    result: Kind::Value(ground),
                    ..
                }
                | Action::Compute {
                    result: Kind::Value(ground),
                    ..
                }
                | Action::Build {
                    result: Kind::Value(ground),
                    ..
                }) = &self.basis.events[*value].action
                else {
                    bail!("missing owner of borrowed argument")
                };
                let last = self
                    .result
                    .forwarded
                    .get(&k)
                    .and_then(|steps| steps.last())
                    .map_or(access.kind, |s| s.kind);
                if last == BorrowKind::Shared {
                    Kind::Shared(ground.clone())
                } else {
                    Kind::Mutable(ground.clone())
                }
            }
            Action::Borrow { source, access, .. } => {
                let place = &f.bindings.get(source.slot).context("missing binding")?.ty;
                let ground = match (place, access.through) {
                    (Kind::Value(g), false) | (Kind::Mutable(g), true) => g,
                    _ => bail!("wrong place for reference"),
                };
                let last = self
                    .result
                    .forwarded
                    .get(&k)
                    .and_then(|steps| steps.last())
                    .map_or(access.kind, |s| s.kind);
                if last == BorrowKind::Shared {
                    Kind::Shared(ground.clone())
                } else {
                    Kind::Mutable(ground.clone())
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
        ensure!(
            given == *expected,
            "wrong delivered reference type: {given:?} at {k}, expected {expected:?}"
        );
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
        // A direct copy through Index strips one layer of address.
        // The element check compares the written destination with
        // the entire inner type, including its lifetime positions.
        if reference(ty) && elements::copy(self.basis.f, self.basis.events, user)?.is_none() {
            self.reference_input(source, ty)?;
        }
        self.recipient(source, Some(user))
    }

    pub(super) fn application(&mut self, e: &Expr) -> Result<Id> {
        let Form::Call {
            forward,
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
            .get(&path.bounds())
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
        ensure!(site.literal == *text, "wrong immediate literal");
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
                        } else if matches!(
                            views.get(&n),
                            Some(
                                history::View::SavedPointer | history::View::PromotedAddress { .. }
                            )
                        ) {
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
                // A borrowed pointer retains the binding type in the
                // account. The additional address is checked by view.
                let k = if matches!(views.get(&n), Some(history::View::Pointer)) {
                    self.expression(a)?
                } else {
                    self.operand(a)?
                };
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
                    Form::Call { .. } | Form::Lend { .. } => None,
                    _ => bail!("no binding behind slice"),
                };

                &[0]
            }
            Callee::Index(_) => &[0],
            Callee::Returned { ref direct, .. } => direct,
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
                stored: false,
            });
        }
        if let Callee::Returned { ref stored, .. } = site.target {
            for &position in stored {
                let output = parameters
                    .last()
                    .and_then(|row| row.first())
                    .context("no output position")?;
                ensure!(
                    reference(&e.ty)
                        && *output != 0
                        && parameters
                            .get(position)
                            .is_some_and(|row| row.contains(output)),
                    "missing position of a stored argument"
                );
                obligations.push(history::RequiredInput {
                    position,
                    site: site.operands[position],
                    stored: true,
                });
            }
            obligations.sort_by_key(|r| r.position);
        }
        let borrowed = args.iter().any(|a| a.ty.has_lifetimes());
        if borrowed {
            self.need(At::Complete)?;
        }
        let k = self.checked_call(e, *path, definition, borrowed, &inputs)?;
        // Only a dot call has a written receiver. An overloaded
        // comparison also has a first operand before its token.
        if site.method {
            ensure!(
                site.operands.first().is_some_and(|a| a.end <= path.start)
                    && site.operands[1..].iter().all(|a| path.end <= a.start),
                "misplaced method arguments"
            );
            self.result.method_arity.insert(k, site.operands.len() - 1);
        }
        let Action::Call {
            views: claimed,
            parameters: groups,
            args: actual,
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
            *actual == inputs && views == claimed && parameters == groups,
            "wrong call or operand producer"
        );
        ensure!(*actual_range == key, "wrong range operand");
        ensure!(
            *requires == obligations && *base == source,
            "wrong required input, occurrence or String receiver"
        );
        if let Some(step) = forward {
            self.adjust(Some(k), *step, k + 1)?;
        }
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
            .get(&field.token.bounds())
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
