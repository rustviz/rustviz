//! Consume producers in order. Recover the identity of the value
//! supplied by each subtree, whether or not its result has an arrow.
use super::*;
use history::{Action::*, Element};

// The implicit read of an update is part of its operator. No source
// expression, including a second use of that name, can claim it.
pub(super) fn produces(action: &Action) -> bool {
    matches!(
        action,
        Read {
            mode: Mode::Copy | Mode::Share | Mode::Move,
            ..
        } | Load {
            implicit: false,
            ..
        } | Borrow { .. }
            | Lend { .. }
            | EndTemporary { .. }
            | Build { .. }
            | Compute { .. }
            | Call { .. }
    )
}

impl Scan<'_> {
    fn next(&mut self) -> Result<Id> {
        self.producers.pop_front().context("missing operand")
    }
    fn owner(&mut self, x: &Expr, access: history::Access, at: Site) -> Result<Input> {
        ensure!(
            whole(&x.ty)
                && matches!(
                    x.form,
                    Form::Call { .. } | Form::Build { .. } | Form::Format { .. }
                )
                && x.site == at
                && !access.through,
            "wrong temporary supplier"
        );
        let Input::From(k) = self.expression(x)? else {
            bail!("missing temporary")
        };
        let loan = self.next()?;
        let event = &self.basis.events[loan];
        ensure!(
            loan == k + 1
                && event.row == at.last
                && self.basis.positions[loan] == at.end
                && matches!(event.action,Lend{value,site,access:a} if value==k && site==at && a==access),
            "temporary loan"
        );
        self.owners.push((k, drops(&x.ty), at));
        Ok(Input::From(loan))
    }

    pub(super) fn ends(&mut self, base: usize, scope: Site) -> Result<Option<Id>> {
        let mut after = None;
        let mut owners = self.owners.split_off(base);
        // For nested calls the same token may start both places.
        // Enter the enclosing one first. Charge destruction only
        // after the end of the initializer.
        owners.sort_by_key(|&(_, glue, site)| {
            if glue {
                (site.end, 1, std::cmp::Reverse(site.start))
            } else {
                (site.start, 0, std::cmp::Reverse(site.end))
            }
        });
        for (k, glue, _) in owners.into_iter().rev() {
            let id = self.next()?;
            let event = &self.basis.events[id];
            ensure!(
                after.is_none_or(|j| j == id)
                    && event.row == scope.last
                    && self.basis.positions[id] == scope.end
                    && matches!(event.action,EndTemporary{value,dropped,end}
                   if value==k && dropped==glue && end==scope.end),
                "wrong temporary end"
            );
            after = Some(id + 1);
        }
        Ok(after)
    }

    // Only a single name, address or further block can supply a
    // mutable pointer. Locate its private reborrows here. The one
    // on the address is immediate, each enclosing one follows its
    // own close (including any destruction there).
    pub(super) fn expression(&mut self, e: &Expr) -> Result<Input> {
        match &e.form {
            Form::Block(b) => return self.scope(b, false),
            Form::Lend { .. } => bail!("loan outside a call"),
            Form::Borrow {
                source,
                access,
                forward,
            } => {
                let id = self.address(*source, *access, source.token.first)?;
                if let Some(step) = forward {
                    self.adjust(id, *step, id + 1)?;
                }
                return Ok(Input::From(id));
            }
            Form::Read(p) | Form::Share(p) => {
                let id = self.next()?;
                let expected = if matches!(e.form, Form::Share(_)) {
                    Mode::Share
                } else if takes(&e.ty) {
                    Mode::Move
                } else {
                    Mode::Copy
                };
                ensure!(
                    matches!(&self.basis.events[id].action, Read{source,mode,..}
                    if source==p && *mode==expected)
                        && self.basis.f.bindings[p.slot].ty == e.ty,
                    "wrong written read"
                );
                return Ok(Input::From(id));
            }
            Form::Load(p) => {
                let id = self.next()?;
                ensure!(
                    matches!(&self.basis.events[id].action, Load{source,result,implicit:false,..}
                    if source==p && *result==e.ty),
                    "wrong written dereference"
                );
                return Ok(Input::From(id));
            }
            Form::Build { shape, fields } => {
                let supply = fields
                    .iter()
                    .map(|f| self.expression(&f.value))
                    .collect::<Result<Vec<_>>>()?;
                let id = self.next()?;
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
                return Ok(Input::From(id));
            }
            Form::Calculate { op, args } => {
                let supply = args
                    .iter()
                    .map(|x| self.expression(x))
                    .collect::<Result<Vec<_>>>()?;
                let id = self.next()?;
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
                return Ok(Input::Computed(id));
            }
            Form::Update { value, op, .. } => {
                let right = self.expression(value)?;
                let id = self.next()?;
                ensure!(
                    matches!(&self.basis.events[id].action, Compute{site,operator,args,..}
                    if *site==e.site && operator==op && args.get(1)==Some(&right)),
                    "wrong update"
                );
            }
            Form::Assign { value, .. } => {
                self.expression(value)?;
            }
            Form::Call {
                path,
                definition,
                parameters,
                views,
                args,
                text,
            } => {
                let mut inputs = Vec::new();
                if text.is_some() {
                    inputs.push(Input::Constant);
                }
                ensure!(
                    args.windows(2).all(|p| p[0].site.end <= p[1].site.start),
                    "ordinary call argument order"
                );
                use history::View;
                ensure!(
                    views.keys().all(|&i| i < args.len()) && (text.is_none() || views.is_empty()),
                    "conversion without an operand"
                );
                for (index, arg) in args.iter().enumerate() {
                    let view = views.get(&index);
                    let input = if let Form::Lend {
                        value,
                        access,
                        forward,
                    } = &arg.form
                    {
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
                            self.adjust(k, *step, k + 1)?;
                        }
                        input
                    } else {
                        self.expression(arg)?
                    };
                    if let Some(View::PromotedText { site, .. }) = view {
                        ensure!(
                            arg.ty == Kind::STR
                                && matches!(arg.form, Form::Literal(s) if site.start<=s.start && s.end<=site.end)
                                && input == Input::Constant,
                            "wrong promoted text"
                        );
                    } else if let Some(view) = view {
                        let Input::From(id) = input else {
                            bail!("constant view")
                        };
                        match view {
                            View::PromotedText { .. } => bail!("promotion delivered by name"),
                            View::SavedPointer => {
                                ensure!(
                                    arg.ty.is_reference()
                                        && matches!(
                                            self.basis.events[id].action,
                                            Borrow { .. }
                                                | Lend { .. }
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
                                    id,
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
                    inputs.push(input);
                }
                let borrowed = args.iter().any(|x| x.ty.has_lifetimes());
                let id = self.call(e, *path, definition, borrowed)?;
                ensure!(
                    matches!(&self.basis.events[id].action,
                    Action::Call { format: None, args, parameters: groups, views: supplied, .. } if *args == inputs && groups == parameters && views == supplied),
                    "wrong ordinary call"
                );
                return Ok(Input::From(id));
            }
            Form::Format {
                path,
                definition,
                args,
                format,
            } => {
                let mut fields = Vec::with_capacity(args.len());
                let base = self.owners.len();
                for (arg, at) in format_sites(args, e.ungrouped) {
                    let input = match arg {
                        FormatInput::Variable(p) => {
                            Input::From(self.address(*p, history::Access::SHARED, at.last)?)
                        }
                        FormatInput::Produced(x) => {
                            ensure!(
                                (scalar(&x.ty) || whole(&x.ty))
                                    && matches!(
                                        x.form,
                                        Form::Call { .. }
                                            | Form::Calculate { .. }
                                            | Form::Build { .. }
                                            | Form::Format { .. }
                                    ),
                                "wrong format result"
                            );
                            if whole(&x.ty) {
                                self.owner(x, history::Access::SHARED, at)?
                            } else {
                                self.expression(x)?
                            }
                        }
                    };
                    let (Input::From(id) | Input::Computed(id)) = input else {
                        bail!("missing scalar producer")
                    };
                    ensure!(
                        self.basis.positions[id] == at.end,
                        "wrong format operand position"
                    );
                    fields.push(input);
                }
                let after = self.ends(base, e.ungrouped)?;
                let id = self.call(e, *path, definition, !args.is_empty())?;
                ensure!(after.is_none_or(|j| j == id), "event after temporary end");
                // All operands were taken from the producer queue
                // strictly in order, including the enclosing call.
                let Action::Call {
                    format: Some(shape),
                    args: inputs,
                    views,
                    ..
                } = &self.basis.events[id].action
                else {
                    bail!("missing format tuple")
                };
                ensure!(
                    shape == format && *inputs == fields && views.is_empty(),
                    "wrong format argument"
                );
                return Ok(Input::From(id));
            }
            Form::Literal(_) => {}
        }
        Ok(Input::Constant)
    }

    // Match calls in evaluation order, including scalar producers
    // which can leave no separate result mark. Consume each once.
    fn call(&mut self, e: &Expr, path: Site, definition: &str, complete: bool) -> Result<Id> {
        let id = self.next()?;
        let events = self.basis.events;
        ensure!(
            matches!(&events[id].action,
                Action::Call { path: p, definition: d, result, .. }
                if *p == path && d == definition && *result == e.ty)
                && self.basis.positions[id] == e.site.end,
            "wrong call at written expression"
        );
        let boundary = self.basis.completion(id);
        ensure!(boundary.is_some() == complete, "wrong call completion");
        if let Some(end) = boundary {
            ensure!(
                events[end].row == e.ungrouped.last
                    && self.basis.positions[end] == self.basis.positions[id],
                "wrong call completion"
            );
        }
        Ok(id)
    }

    fn address(&mut self, name: written::Place, kind: history::Access, dot: usize) -> Result<Id> {
        let id = self.next()?;
        let event = &self.basis.events[id];
        ensure!(
            matches!(event.action,Action::Borrow{source,access,..} if source==name && access==kind)
                && event.row == dot,
            "wrong address or borrow dot"
        );
        Ok(id)
    }
}
