//! Derive the marks owed by the compiler's aggregate operands. Direct
//! arrows are permissible only as one uninterrupted prefix of the
//! installation of a new binding. All other products have an identity
//! of their own, even ones without any input.
use super::*;
use crate::steps::{
    history::{Constructor, Element, Initialization, Literal},
    words::{Assembly, Delivery, Product, Repetition, Supply},
};

fn product(name: impl Fn(Slot) -> String, h: &Facts<'_>, id: Id) -> Result<Product> {
    let Action::Build {
        shape,
        fields,
        result,
        ..
    } = &h.events[id].action
    else {
        bail!("no product")
    };
    Ok(match &shape.constructor {
        Constructor::Variant { name, .. } => Product::Variant(result.clone(), name.clone()),
        Constructor::EmptyVector => {
            ensure!(fields.is_empty() && drops(result), "invalid empty vector");
            Product::EmptyVector(result.clone())
        }
        Constructor::List => {
            ensure!(!fields.is_empty() && drops(result), "invalid list");
            Product::List(result.clone(), fields.len())
        }
        Constructor::Repeat {
            element,
            initialization,
        } => {
            let [_, count] = fields.as_slice() else {
                bail!("repeat requires one value and one length")
            };
            let length = match &count.element {
                Element::Produced(_) => None,
                Element::Constant {
                    value:
                        history::Constant {
                            value:
                                Literal::Scalar {
                                    ty: Kind::Value(Ground::Usize),
                                    bits,
                                },
                            ..
                        },
                    ..
                } => Some(u128::from_str_radix(bits, 16).context("invalid length")?),
                _ => bail!("length must be a usize"),
            };
            let input = &fields[0].element;
            let loop_used = match initialization {
                Initialization::Clone => Some(true),
                Initialization::Fill => Some(false),
                Initialization::TestZero => match input {
                    Element::Constant {
                        value:
                            history::Constant {
                                value: Literal::Scalar { bits, .. },
                                ..
                            },
                        ..
                    } => Some(u128::from_str_radix(bits, 16).context("missing scalar bits")? != 0),
                    _ => None,
                },
            };
            let effect = match (length, loop_used) {
                (Some(0), _) => {
                    if drops(element) {
                        Repetition::Dropped
                    } else {
                        Repetition::Evaluated
                    }
                }
                (Some(1), _) => Repetition::Kept,
                (None, None) if drops(element) => Repetition::DropIfEmpty,
                (_, None | Some(false)) => Repetition::LengthOnly,
                (None, Some(true)) => Repetition::CloneForLength,
                (Some(n), Some(true)) => {
                    let source = match input {
                        Element::Produced(k)
                            if Some(*k) == id.checked_sub(1)
                                && matches!(element, Kind::Value(_)) =>
                        {
                            match h.events[*k].action {
                                Action::Read {
                                    source,
                                    mode: Mode::Move | Mode::Copy,
                                    ..
                                } => Some(name(source.slot)),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    Repetition::Clones {
                        count: n - 1,
                        source,
                    }
                }
            };
            Product::Repeat {
                effect,
                vector: result.clone(),
                element: element.clone(),
                length,
            }
        }
        Constructor::Tuple | Constructor::Struct => Product::Plain(result.clone()),
    })
}

impl Contract {
    // Determine direct deliveries first, then number the union of
    // the remaining heads. Every visit pays the same head the same way.
    pub(in crate::steps::audit) fn products(file: &File, member: &Member<'_>) -> Result<Vec<Self>> {
        let mut numbers = BTreeMap::new();
        let mut out = Vec::new();
        for h in &member.visits {
            let mut c = Self::default();
            c.constructions(file, member.f, h, &mut numbers)?;
            out.push(c);
        }
        for (i, n) in numbers.values_mut().enumerate() {
            *n = i + 1;
        }
        for (c, h) in out.iter_mut().zip(&member.visits) {
            for (id, e) in h.events.iter().enumerate() {
                let Action::Build { shape, .. } = &e.action else {
                    continue;
                };
                let Some(&number) = numbers.get(&shape.head.start) else {
                    continue;
                };
                c.fresh.remove(&id);
                let identity = Sentence::at(
                    Fact::ResultType(id),
                    Claim::ResultType(
                        number,
                        product(|slot| member.f.bindings[slot].label.clone(), h, id)?,
                    ),
                    shape.head,
                );
                c.builds.insert(
                    id,
                    Diamond {
                        number,
                        label: format!("◇{number}"),
                        identity,
                    },
                );
            }
        }
        Ok(out)
    }

    fn constructions(
        &mut self,
        file: &File,
        f: &Function,
        h: &Facts<'_>,
        numbers: &mut BTreeMap<usize, usize>,
    ) -> Result<()> {
        let mut positions = BTreeSet::new();
        for (id, event) in h.events.iter().enumerate() {
            let Action::Build {
                shape,
                site,
                fields,
                result,
            } = &event.action
            else {
                continue;
            };
            let direct = shape.constructor == Constructor::Tuple
                && matches!(h.events.get(id + 1).map(|e| &e.action),
                    Some(Action::Store {target, input: Input::From(k), ..} | Action::Write {target, input: Input::From(k), ..})
                    if *k == id && target.token != f.bindings[target.slot].token);
            let finish = if direct {
                site.last
            } else {
                end_row(file, *site, shape.head.start)?
            };
            ensure!(
                event.row == finish
                    && matches!(result, Kind::Value(Ground::Whole(_)))
                    && site.start <= shape.head.start
                    && shape.head.end <= site.end,
                "wrong completion"
            );
            ensure!(
                positions.insert(shape.head.start),
                "two constructions with one head"
            );
            self.groups.insert(Fact::Event(id), Fact::Event(id));
            // Start at the first contribution and advance once per real
            // producer. Constants have their own place within a cut.
            let first = fields.first().map_or(id, |a| match a.element {
                Element::Constant { cut, .. } => cut,
                Element::Produced(i) => i,
            });
            let mut cursor = first;
            let mut direct = true;
            let mut assigned = BTreeSet::new();
            let mut previous = shape.head.end;
            for (n, a) in fields.iter().enumerate() {
                let field = &a.field;
                ensure!(
                    assigned.insert(field.index)
                        && field.index < fields.len()
                        && previous <= field.expression.start
                        && field.expression.end < site.end
                        && field.label.is_some() == field.name.is_some(),
                    "field position"
                );
                previous = field.expression.end;
                match a.element {
                    Element::Produced(k) => {
                        ensure!(k >= cursor && k < id, "input producer out of order");
                        direct &= cursor == k && !matches!(h.events[k].action, Action::Save { .. });
                        cursor = k + 1;
                    }
                    Element::Constant { cut, ref value, .. } => {
                        if literals::direct(file, field.expression, value)? {
                            self.direct_literals.insert((id, n));
                        }
                        ensure!(cut >= cursor && cut <= id, "literal out of order");
                        direct &= cursor == cut;
                        cursor = cut;
                    }
                }
            }
            let span = first + 1..=id + 1;
            let interrupted = h.gaps.iter().any(|g| span.contains(&g.cut))
                || h.closes
                    .iter()
                    .any(|c| (site.start..site.end).contains(&c.block.start))
                || h.shared.ends.iter().any(|end| match end.point {
                    history::End::Use(last) => (first..id).contains(&last.after),
                    history::End::Entry { turn, .. } => {
                        (first + 1..=id).contains(&h.turns[turn].start)
                    }
                });
            if direct && cursor == id && !interrupted {
                if let Some(Action::Write {
                    target,
                    input: Input::From(k),
                    ..
                }) = h.events.get(id + 1).map(|e| &e.action)
                {
                    let b = &f.bindings[target.slot];
                    if *k == id && target.token == b.token && target.slot >= f.parameters {
                        ensure!(
                            b.ty == *result && b.declared.end >= site.end,
                            "wrong fresh receipt"
                        );
                        self.fresh.insert(id, (id + 1, *target));
                        continue;
                    }
                }
            }
            numbers.insert(shape.head.start, 0);
        }
        Ok(())
    }

    fn subject(&self, id: Id) -> Result<Subject> {
        let sign = self.builds.get(&id).context("no independent result")?;
        Ok(Subject::Build(id, sign.number))
    }

    pub(super) fn fields(
        &mut self,
        file: &File,
        h: &Facts<'_>,
        id: Id,
        seen: &mut BTreeSet<Id>,
    ) -> Result<()> {
        let Action::Build { shape, fields, .. } = &h.events[id].action else {
            bail!("no fields")
        };
        let (to, binding) = match self.fresh.get(&id) {
            Some((_, p)) => (Subject::Slot(p.slot), Some(p.token)),
            None => (self.subject(id)?, None),
        };
        let last = (0..fields.len()).rfind(|&n| !self.direct_literals.contains(&(id, n)));
        for (n, a) in fields.iter().enumerate() {
            let field = &a.field;
            let position = match (&shape.constructor, &field.name) {
                (Constructor::Tuple, None) => format!("element {}", field.index),
                (Constructor::List, None) => format!("element {n}"),
                (Constructor::Repeat { .. }, None) => ["value to repeat", "length"]
                    .get(n)
                    .context("unexpected repetition argument")?
                    .to_string(),
                (_, Some(s)) => format!("field {s}"),
                (_, None) => format!("field {}", field.index),
            };
            let (fact, order, row, origin, supply, from, moves) = match &a.element {
                Element::Constant { value, cut, row } => {
                    ensure!(
                        field.expression.start <= value.site.start
                            && value.site.end <= field.expression.end
                            && (field.expression.first..=field.expression.last).contains(row),
                        "literal outside field"
                    );
                    if self.direct_literals.contains(&(id, n)) {
                        continue;
                    }
                    let supply = if matches!(
                        value.value,
                        Literal::Scalar { .. } | Literal::Text(_) | Literal::Address(_)
                    ) {
                        Supply::Block
                    } else {
                        Supply::Unit
                    };
                    (
                        Fact::Element(id, n),
                        *cut,
                        *row,
                        value.site,
                        supply,
                        None,
                        false,
                    )
                }
                Element::Produced(k) => {
                    ensure!(*k < id, "late field input");
                    let supplier = if let Action::Save { choice, .. } = h.events[*k].action {
                        ensure!(field.expression == choice, "choice in another position");
                        let (_, _, source) =
                            results::chosen_input(self, h, *k, id, shape.head, seen)?;
                        if let Some(v) = source {
                            ensure!(seen.insert(v), "reused chosen input");
                        }
                        source.unwrap_or(*k)
                    } else {
                        ensure!(seen.insert(*k), "reused field input");
                        *k
                    };
                    let supplier = h.visible_source(supplier)?;
                    let k = &supplier;
                    let e = &h.events[supplier];
                    let (origin, supply, port, moves) = match &e.action {
                        Action::Borrow { source, access, .. } => {
                            ensure!(
                                access.kind != BorrowKind::Reserved,
                                "reserved construction input"
                            );
                            let weakened = h
                                .shared
                                .forwarded
                                .get(k)
                                .and_then(|s| s.last())
                                .is_some_and(|step| step.kind == BorrowKind::Shared);
                            (
                                source.token,
                                Supply::Address {
                                    owner: self.columns[source.slot].label.clone(),
                                    access: *access,
                                    weakened,
                                },
                                Some(Subject::Slot(source.slot)),
                                false,
                            )
                        }
                        Action::Load {
                            source,
                            implicit: false,
                            ..
                        } => {
                            let (p, _) = h.indirect.get(k).context("missing field access")?;
                            (
                                source.token,
                                Supply::Through(p.clone()),
                                Some(Subject::Slot(source.slot)),
                                false,
                            )
                        }
                        Action::Read { source, mode, .. } => {
                            let b = &self.columns[source.slot];
                            let by_move = takes(&b.kind);
                            ensure!(
                                (matches!(mode, Mode::Copy | Mode::Move)
                                    || *mode == Mode::Share && matches!(b.kind, Kind::Shared(_)))
                                    && (*mode == Mode::Move) == by_move,
                                "wrong field access"
                            );
                            let name = b.label.clone();
                            let supply = if by_move {
                                Supply::Move(name)
                            } else {
                                Supply::Copy(name)
                            };
                            (
                                source.token,
                                supply,
                                Some(Subject::Slot(source.slot)),
                                by_move,
                            )
                        }
                        Action::Call { path, result, .. } => {
                            let port = Subject::Call(*k);
                            (
                                *path,
                                if reference(result) {
                                    let word =
                                        self.results.get(k).context("missing returned address")?;
                                    let Claim::ReferenceResult {
                                        call,
                                        owners,
                                        form,
                                        to,
                                        ..
                                    } = &word.claim
                                    else {
                                        bail!("not a returned contribution")
                                    };
                                    let element = match to {
                                        crate::steps::words::Receipt::Part => None,
                                        crate::steps::words::Receipt::Element(copy)
                                            if copy.use_as
                                                == crate::steps::words::ElementUse::Part =>
                                        {
                                            Some(copy.clone())
                                        }
                                        _ => bail!("incorrect contribution"),
                                    };
                                    Supply::Reference {
                                        call: call.clone(),
                                        element,
                                        owners: owners.clone(),
                                        alternatives: Vec::new(),
                                        mutable: matches!(result, Kind::Mutable(_)),
                                        slice: matches!(
                                            form,
                                            crate::steps::words::ResultForm::Converted
                                        ),
                                    }
                                } else {
                                    Supply::Call(self.name(port).to_owned(), result.clone())
                                },
                                Some(port),
                                takes(result),
                            )
                        }
                        Action::Compute { site, .. } => (*site, Supply::Calculation, None, false),
                        Action::Save { input, .. } => (
                            e.arm_value.context("missing selected field expression")?,
                            match input {
                                Input::Constant => Supply::Value,
                                Input::Computed(_) => Supply::Calculation,
                                Input::From(_) => bail!("missing selected field transfer"),
                            },
                            None,
                            false,
                        ),
                        Action::Build { shape, result, .. } => {
                            let port = self.subject(*k)?;
                            let number = self.builds[k].number;
                            (
                                shape.head,
                                Supply::Built(number, result.clone()),
                                Some(port),
                                takes(result),
                            )
                        }
                        _ => bail!("wrong field producer"),
                    };
                    ensure!(
                        field.expression.start <= origin.start
                            && origin.end <= field.expression.end,
                        "field supplied by another expression"
                    );
                    (
                        Fact::Event(*k),
                        *k,
                        results::supplied_row(file, h, *k)?,
                        origin,
                        supply,
                        port,
                        moves,
                    )
                }
            };
            let claim = Claim::Contribute {
                from: supply,
                position,
                product: product(|slot| self.columns[slot].label.clone(), h, id)?,
                assembly: if let Subject::Build(_, number) = to {
                    Assembly::Number(number)
                } else {
                    Assembly::Binding(self.name(to).into())
                },
            };
            let mut word = Sentence::at(fact, claim, origin);
            if let Fact::Event(k) = fact {
                if let Action::Call { ref requires, .. } = h.events[k].action {
                    for r in requires {
                        word = word.to(Some(r.site));
                    }
                }
            }
            let word = word
                .to(field.label)
                .to(Some(shape.head))
                .to(binding)
                .with_sites(match fact {
                    Fact::Event(k) => h.indirect.get(&k).map_or(&[][..], |p| p.1.as_slice()),
                    _ => &[],
                });
            // Only the final visible delivery can share a height with
            // an uninterrupted fresh receipt. Literals have no track.
            let join = binding.is_some() && Some(n) == last && row == h.events[id].row;
            self.groups
                .insert(fact, if join { Fact::Event(id) } else { fact });
            if let Subject::Slot(s) = to {
                self.columns[s].add(order, row, word.clone(), Access::None);
            }
            if let Some(port) = from {
                if let Subject::Slot(s) = port {
                    let col = &mut self.columns[s];
                    col.add(
                        order,
                        row,
                        word.clone(),
                        if moves { Access::None } else { col.full },
                    );
                }
                ensure!(
                    self.transfers
                        .insert(
                            order,
                            Transfer {
                                sign: None,
                                row,
                                from: port,
                                to,
                                moves,
                                word,
                            }
                        )
                        .is_none(),
                    "repeated transfer"
                );
            } else if binding.is_none() {
                ensure!(
                    self.loose.insert(fact, (to, row, word)).is_none(),
                    "repeated input sign"
                );
            }
        }
        Ok(())
    }

    pub(super) fn unused(&mut self, h: &Facts<'_>, id: Id) -> Result<()> {
        let port = self.subject(id)?;
        let e = &h.events[id];
        let Action::Build { shape, result, .. } = &e.action else {
            bail!("not a construction")
        };
        let claim = Claim::Finish {
            number: self.builds[&id].number,
            ty: result.clone(),
            to: Delivery::Unused,
        };
        let word = Sentence::event(id, claim, shape.head);
        ensure!(
            self.loose.insert(word.fact, (port, e.row, word)).is_none(),
            "duplicate discard"
        );
        Ok(())
    }

    pub(super) fn deliver(&mut self, h: &Facts<'_>, id: Id, dest: Destination<'_>) -> Result<()> {
        let e = &h.events[id];
        let row = match dest {
            Destination::Binding(w, ..) => h.events[w].row,
            _ => e.row,
        };
        let Action::Build {
            shape,
            result,
            fields,
            ..
        } = &e.action
        else {
            bail!("missing build")
        };
        let product = product(|slot| self.columns[slot].label.clone(), h, id)?;
        if let Destination::Binding(write, p, drop) = dest {
            ensure!(
                write > id && row >= e.row && self.receives(h, write, p.slot)? == *result,
                "wrong result installation"
            );
            self.groups.insert(Fact::Event(write), Fact::Event(id));
            if let Some(old) = drop {
                ensure!(
                    if shape.constructor == Constructor::Tuple {
                        old + 1 == id && write == id + 1
                    } else {
                        id + 1 == old && write == old + 1
                    },
                    "wrong replacement order"
                );
                self.groups.insert(Fact::Event(old), Fact::Event(id));
            }
            if let Some(expected) = self.fresh.get(&id) {
                ensure!(
                    *expected == (write, p) && drop.is_none(),
                    "wrong direct arrow target"
                );
                let col = &mut self.columns[p.slot];
                let claim = Claim::Fresh(col.label.clone(), product);
                let word = Sentence::event(id, claim, shape.head).to(Some(p.token));
                ensure!(
                    col.changes.len()
                        == (0..fields.len())
                            .filter(|&n| !self.direct_literals.contains(&(id, n)))
                            .count(),
                    "extra effect among contributions"
                );
                if let Some(last) = col.changes.last_mut().filter(|c| c.row == row) {
                    last.order = write;
                    last.words.push(word);
                    last.after = Some(col.full);
                } else {
                    col.install(write, row, word, None);
                }
                return Ok(());
            }
        }
        let from = self.subject(id)?;
        let (to, target, delivery) = match dest {
            Destination::Argument(call) => {
                let (name, path) = &self.calls[&call];
                (
                    Subject::Call(call),
                    Some(*path),
                    Delivery::Call(name.clone()),
                )
            }
            Destination::Discard(s) => (
                Subject::Slot(s),
                None,
                Delivery::Named(self.columns[s].label.clone()),
            ),
            Destination::Return => (Subject::Caller, None, Delivery::Caller),
            Destination::Saving(_, r) => (
                Subject::Slot(r.slot),
                Some(r.anchor),
                Delivery::Named(format!("the result of the {} expression", r.keyword)),
            ),
            Destination::Binding(write, p, _) if h.indirect.contains_key(&write) => (
                Subject::Slot(p.slot),
                Some(p.token),
                Delivery::Through(h.indirect[&write].0.clone()),
            ),
            Destination::Binding(_, p, old) => {
                let name = self.columns[p.slot].label.clone();
                let d = match old {
                    Some(_) if h.turns.is_empty() => Delivery::Replace(name),
                    _ => Delivery::Named(name),
                };
                (Subject::Slot(p.slot), Some(p.token), d)
            }
        };
        let claim = Claim::Finish {
            number: self.builds[&id].number,
            ty: result.clone(),
            to: delivery,
        };
        let link = match dest {
            Destination::Binding(write, ..) => {
                h.indirect.get(&write).map_or(&[][..], |p| p.1.as_slice())
            }
            _ => &[],
        };
        let word = Sentence::event(id, claim, shape.head)
            .to(target)
            .with_sites(link);
        match dest {
            Destination::Saving(i, r) => {
                // The diamond delivers the finished product to the
                // waiting place. The later installation has its own dot.
                ensure!(i == id + 1, "interrupted product delivery");
                self.groups.insert(Fact::Event(i), Fact::Event(id));
                self.columns[r.slot].add(i, row, word.clone(), Access::Waiting)
            }
            Destination::Binding(write, p, drop)
                if !h.turns.is_empty() && !h.indirect.contains_key(&write) =>
            {
                self.columns[p.slot].install(write, row, word.clone(), drop.map(|k| (k, p.token)));
            }
            Destination::Binding(write, p, drop) => {
                // The one public transfer says whether anything had
                // to drop first. Require that exact drop on this dot.
                let col = &mut self.columns[p.slot];
                col.changes.push(Change {
                    order: write,
                    row,
                    words: vec![word.clone()],
                    destruction: drop,
                    after: Some(col.full),
                });
            }
            Destination::Discard(s) => self.columns[s].add(id, row, word.clone(), Access::Read),
            _ => {}
        }
        ensure!(
            self.transfers
                .insert(
                    id,
                    Transfer {
                        sign: None,
                        row,
                        from,
                        to,
                        moves: takes(result),
                        word,
                    }
                )
                .is_none(),
            "duplicate result"
        );
        Ok(())
    }
}
