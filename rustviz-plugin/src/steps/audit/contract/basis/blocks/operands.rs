//! Consume producers in order. Recover the identity of the value
//! supplied by each subtree, whether or not its result has an arrow.
use super::*;
use history::{Action::*, Element};

impl Scan<'_> {
    fn expression_input(&mut self, expression: &Expr) -> Result<Input> {
        let source = self.expression(expression)?;
        Ok(self.input(source))
    }

    pub(super) fn temporary_input(&mut self, arg: &Expr) -> Result<Id> {
        let Form::Lend {
            value,
            access,
            forward,
        } = &arg.form
        else {
            bail!("not a temporary input")
        };
        let Kind::Value(v) = &value.ty else {
            bail!("pointer as temporary")
        };
        let given = forward.map(|f| f.kind).unwrap_or(access.kind);
        ensure!(
            forward.is_none() || access.kind == BorrowKind::Mutable,
            "private loan without a mutable base"
        );
        ensure!(
            matches!((&arg.ty, given),
                            (Kind::Shared(t), BorrowKind::Shared) | (Kind::Mutable(t), BorrowKind::Reserved | BorrowKind::Mutable) if t==v),
            "wrong temporary argument"
        );
        let input = self.owner(value, *access, arg.site)?;
        if let Some(step) = forward {
            let Input::From(k) = input else {
                bail!("untraceable temporary")
            };
            self.adjust(Some(k), *step, k + 1)?;
        }

        let Input::From(k) = input else {
            bail!("missing temporary")
        };
        Ok(k)
    }
    pub(super) fn view(
        &mut self,
        arg: &Expr,
        view: Option<&history::View>,
        input: &Input,
    ) -> Result<()> {
        use history::View;
        if let Some(View::PromotedAddress { site, .. }) = view {
            ensure!(
                arg.ty.literal_address()
                    && matches!(arg.form,Form::Literal(s) if *site==s)
                    && *input == Input::Constant,
                "wrong promoted address"
            );
        } else if let Some(View::PromotedText { site, .. }) = view {
            ensure!(
                arg.ty == Kind::STR
                    && matches!(arg.form, Form::Literal(s) if site.start<=s.start && s.end<=site.end)
                    && *input == Input::Constant,
                "wrong promoted text"
            );
        } else if let Some(view) = view {
            let Input::From(id) = *input else {
                bail!("constant view")
            };
            match view {
                View::PromotedText { .. } | View::PromotedAddress { .. } => {
                    bail!("promotion delivered by name")
                }
                View::SavedPointer => {
                    ensure!(
                        arg.ty.is_reference()
                            && matches!(
                                self.basis.events[id].action,
                                Borrow { .. }
                                    | Lend { .. }
                                    | Call { .. }
                                    | Read {
                                        mode: Mode::Share | Mode::Copy,
                                        ..
                                    }
                            ),
                        "missing inner pointer"
                    );
                }
                View::Pointer => {
                    ensure!(
                        matches!(self.basis.events[id].action, Borrow {source, access, .. }
                                    if access.direct_shared() && arg.ty.is_reference() && arg.ty==self.basis.f.bindings[source.slot].ty),
                        "wrong pointer at argument"
                    );
                }
                View::MutableSlice => {
                    ensure!(
                        matches!(self.basis.events[id].action, Borrow { access, .. } | Lend { access, .. }
                                    if access.kind == BorrowKind::Mutable),
                        "missing mutable access before conversion"
                    );
                    self.adjust(
                        Some(id),
                        Forwarding {
                            kind: BorrowKind::Reserved,
                            storage: None,
                        },
                        id + 1,
                    )?;
                }
                View::Slice | View::Text => {
                    ensure!(matches!(arg.ty, Kind::Shared(_)), "missing shared view");
                }
            }
        }

        Ok(())
    }
    pub(super) fn owner(&mut self, x: &Expr, access: history::Access, at: Site) -> Result<Input> {
        ensure!(
            (whole(&x.ty) || scalar(&x.ty) && x.ty != Kind::UNIT)
                && (matches!(
                    x.form,
                    Form::Choose { .. } | Form::Block(_) | Form::Mention { .. }
                ) || matches!(
                    x.form,
                    Form::Call { .. }
                        | Form::Build { .. }
                        | Form::Format { .. }
                        | Form::Calculate { .. }
                ))
                && at.start <= x.site.start
                && x.site.end <= at.end
                && !access.through,
            "wrong temporary supplier"
        );
        let (Input::From(k) | Input::Computed(k)) = self.saved_input(x)? else {
            bail!("missing temporary")
        };
        let address = at;
        let at = x.site;
        let loan = self.need(At::Lend(k))?;
        let event = &self.basis.events[loan];
        ensure!(
            k < loan
                && self.result.lent.insert(k, at).is_none()
                && event.row == at.last
                && self.basis.positions[loan] == at.end
                && matches!(event.action,Lend{value,site,access:a,address:s} if value==k && site==at && a==access && address==s),
            "temporary loan"
        );
        Ok(Input::From(loan))
    }

    pub(super) fn product_or_calculation(&mut self, e: &Expr) -> Result<Id> {
        match &e.form {
            Form::Build { shape, fields } => {
                if shape.constructor == history::Constructor::List
                    && !e.ty.inner_lifetimes().is_empty()
                {
                    let start = self.need(At::PrepareList(shape.head))?;
                    ensure!(
                        self.basis.events[start].row == shape.head.last
                            && self.basis.positions[start] == shape.head.end,
                        "wrong date for list storage"
                    );
                }
                let supply = fields
                    .iter()
                    .map(|f| {
                        let producer = self.operand(&f.value)?;
                        Ok(self.input(producer))
                    })
                    .collect::<Result<Vec<_>>>()?;
                let id = self.need(At::Build(e.site))?;
                for arg in &supply {
                    if let Input::From(k) = arg.address(self.basis.events) {
                        self.recipient(Some(*k), Some(id))?;
                    }
                }
                let Build {
                    shape: which,
                    site,
                    result,
                    fields: given,
                } = &self.basis.events[id].action
                else {
                    bail!("missing product")
                };
                ensure!(
                    shape == which
                        && e.site == *site
                        && e.ty == *result
                        && fields.len() == given.len(),
                    "wrong construction"
                );
                for ((input, field), part) in supply.into_iter().zip(fields).zip(given) {
                    ensure!(
                        field.field == part.field
                            && match (input, &part.element) {
                                (Input::From(k) | Input::Computed(k), Element::Produced(i)) =>
                                    k == *i,
                                (Input::Constant, Element::Constant { value, row, .. }) => field
                                    .constant
                                    .as_ref()
                                    .is_some_and(|(v, r)| v == value && r == row),
                                _ => false,
                            },
                        "wrong expression at construction position"
                    );
                }
                Ok(id)
            }
            Form::Calculate { op, args } => {
                let supply = args
                    .iter()
                    .map(|x| self.expression_input(x))
                    .collect::<Result<Vec<_>>>()?;
                let id = self.need(At::Compute(e.site))?;
                let Compute {
                    operator,
                    site,
                    result,
                    args: inputs,
                    ..
                } = &self.basis.events[id].action
                else {
                    bail!("missing calculation")
                };
                ensure!(
                    inputs.len() != 2 || inputs[0] == Input::Constant || inputs[0] != inputs[1],
                    "operator used an operand twice"
                );
                ensure!(
                    *site == e.site && operator == op && *result == e.ty && *inputs == supply,
                    "wrong calculation input"
                );
                if let Some((call, _)) = elements::copy(self.basis.f, self.basis.events, id)? {
                    self.recipient(Some(call), Some(id))?;
                }
                Ok(id)
            }

            _ => bail!("missing aggregate or calculation"),
        }
    }
    fn saved_input(&mut self, x: &Expr) -> Result<Input> {
        let supplied = self.operand(x)?;
        Ok(self.input(supplied))
    }
    pub(super) fn formatting(&mut self, e: &Expr) -> Result<Id> {
        let Form::Format {
            path,
            definition,
            args,
            format,
        } = &e.form
        else {
            bail!("expected format")
        };
        let mut fields = Vec::with_capacity(args.len());
        for (arg, at) in format_sites(args, e.ungrouped) {
            let input = match arg {
                FormatInput::Variable(p) => {
                    Input::From(self.address(*p, history::Access::SHARED, at.last)?)
                }
                FormatInput::Produced(x) => {
                    ensure!(
                        (scalar(&x.ty) || whole(&x.ty) || matches!(x.ty, Kind::Shared(_)))
                            && (matches!(
                                &x.form,
                                Form::Choose { .. } | Form::Block(_) | Form::Mention { .. }
                            ) || matches!(
                                x.form,
                                Form::Call { .. }
                                    | Form::Calculate { .. }
                                    | Form::Borrow { .. }
                                    | Form::Build { .. }
                                    | Form::Format { .. }
                            )),
                        "wrong format result"
                    );
                    if whole(&x.ty)
                        && !matches!(
                            x.form,
                            Form::Calculate {
                                op: history::Operator::Literal,
                                ..
                            }
                        )
                    {
                        self.owner(x, history::Access::SHARED, at)?
                    } else {
                        self.saved_input(x)?
                    }
                }
            };
            let (Input::From(id) | Input::Computed(id)) = input else {
                bail!("missing scalar producer")
            };
            let point = match arg {
                FormatInput::Produced(x)
                    if !matches!(self.basis.events[id].action, Lend { .. } | Save { .. }) =>
                {
                    self.selected_tail(x)?.end
                }
                _ => at.end,
            };
            ensure!(
                matches!(self.basis.events[id].action,Save{choice,..} if at.start <= choice.start && choice.end <= at.end)
                    || self.basis.positions[id] == point,
                "wrong format operand position"
            );
            fields.push(input);
        }
        if !args.is_empty() {
            self.need(At::Complete)?;
        }
        let id = self.checked_call(e, *path, definition, !args.is_empty(), &fields)?;
        // All operands were taken from the producer queue
        // strictly in order, including the enclosing call.
        let Action::Call {
            format: Some(shape),
            args: inputs,
            views,
            parameters,
            requires,
            slice_of: None,
            range: None,
            ..
        } = &self.basis.events[id].action
        else {
            bail!("missing format tuple")
        };
        ensure!(
            shape == format
                && *inputs == fields
                && views.is_empty()
                && parameters.is_empty()
                && requires.is_empty(),
            "wrong format argument"
        );

        Ok(id)
    }
    // Match calls in evaluation order, including scalar producers
    // which can leave no separate result mark. Consume each once.
    pub(super) fn checked_call(
        &mut self,
        e: &Expr,
        path: Site,
        definition: &str,
        complete: bool,
        inputs: &[Input],
    ) -> Result<Id> {
        let index = self
            .program
            .calls
            .get(&path.bounds())
            .is_some_and(|c| matches!(c.target, declarations::Callee::Index(_)));
        let id = self.need(At::Call(path))?;
        let events = self.basis.events;
        ensure!(
            matches!(&events[id].action,
            Action::Call { path: p, definition: d, result, .. }
            if *p == path && d == definition && match &e.form {
                Form::Call { forward:Some(step), ..} => matches!((result,&e.ty,step.kind),
                    (Kind::Mutable(t),Kind::Shared(u),BorrowKind::Shared)
                    | (Kind::Mutable(t),Kind::Mutable(u),BorrowKind::Mutable | BorrowKind::Reserved) if t==u),
                _=> *result==e.ty,
            }) && self.basis.positions[id] == if index { path.end } else { e.site.end },
            "wrong call at written expression"
        );
        for input in inputs {
            if let Input::From(i) = *input.address(events) {
                self.recipient(Some(i), Some(id))?;
            }
        }
        let boundary = self.basis.completion(id);
        ensure!(boundary.is_some() == complete, "wrong call completion");
        if let Some(end) = boundary {
            ensure!(
                events[end].row == if index { path.last } else { e.ungrouped.last }
                    && self.basis.positions[end] == self.basis.positions[id],
                "wrong call completion"
            );
        }
        Ok(id)
    }
}
