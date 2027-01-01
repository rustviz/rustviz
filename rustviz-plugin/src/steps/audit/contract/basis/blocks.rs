//! Find a place to start a statement by intersecting two sets of
//! bytes. The lexer supplies starts of lines outside tokens. The
//! typed syntax supplies the margins of complete items. Neither set
//! alone suffices, even in a block which emits no instructions.
use super::*;
use std::collections::VecDeque;
use written::{Enclosure, Expr, Form, FormatInput, Forwarding, Scope};

pub(super) struct Break {
    pub first: usize,
    pub last: usize,
    pub cut: Id,
}

#[derive(Default)]
pub(super) struct Syntax {
    pub closes: Vec<Close>,
    pub discards: Vec<Site>,
    pub breaks: Vec<Break>,
    pub forwarded: BTreeMap<Id, Vec<Forward>>,
}

struct Scan<'a> {
    basis: &'a Basis<'a>,
    margins: Vec<(usize, usize)>,
    operands: BTreeMap<(Slot, usize), Id>,
    calls: VecDeque<Id>,
    result: Syntax,
}

impl Basis<'_> {
    pub(super) fn syntax(&self, file: &File) -> Result<Syntax> {
        ensure!(
            self.positions.len() == self.events.len() && self.positions.is_sorted(),
            "missing or unordered positions"
        );
        let mut operands = BTreeMap::new();
        let mut calls = VecDeque::new();
        for (i, e) in self.events.iter().enumerate() {
            if let Action::Borrow { source, .. } | Action::Read { source, .. } = e.action {
                operands.insert((source.slot, source.token.start), i);
            } else if let Action::Call { .. } = e.action {
                calls.push_back(i);
            }
        }
        let mut scan = Scan {
            basis: self,
            margins: vec![],
            operands,
            calls,
            result: Syntax::default(),
        };
        scan.scope(&self.f.body, true)?;
        ensure!(scan.calls.is_empty(), "extra call");
        scan.lines(file)?;
        Ok(scan.result)
    }
}

impl Scan<'_> {
    fn lines(&mut self, file: &File) -> Result<()> {
        // Inspect one token stream for the entire body, including
        // nested blocks. The newline must belong to whitespace.
        let body = self.basis.f.body.block;
        let text = fragment(file, body).context("missing body")?;
        self.margins.sort_unstable();
        let mut margins = self.margins.iter().copied().peekable();
        let mut end = body.start;
        let mut row = body.first;
        for token in tokenize(text, FrontmatterAllowed::No) {
            end += token.len as usize;
            while file.lines.get(row).is_some_and(|&p| p <= end) {
                let p = file.lines[row];
                row += 1;
                if token.kind != K::Whitespace {
                    continue;
                }
                while margins.next_if(|&(_, to)| to < p).is_some() {}
                let Some(&(from, _)) = margins.peek() else {
                    return Ok(());
                };
                if p <= from {
                    continue;
                }
                let cut = self.basis.positions.partition_point(|&point| point < p);
                if let Some(prev) = self.result.breaks.last_mut() {
                    if prev.last + 1 == row && prev.cut == cut && file.lines[prev.last - 1] > from {
                        prev.last = row;
                        continue;
                    }
                }
                self.result.breaks.push(Break {
                    first: row,
                    last: row,
                    cut,
                });
            }
        }
        Ok(())
    }

    fn scope(&mut self, scope: &Scope, outer: bool) -> Result<Option<Id>> {
        let block = scope.block;
        let f = self.basis.f;
        let mut slots = if outer {
            (0..f.parameters).collect()
        } else {
            Vec::new()
        };
        let mut statements = Vec::new();
        let mut from = block.start + 1;
        for s in &scope.statements {
            self.margins.push((from, s.site.start));
            statements.push(s.site);
            from = s.site.end;
            let expr = match &s.action {
                written::Action::Let { slot, value } => {
                    ensure!(
                        f.bindings[*slot].declared == s.site,
                        "different declaration extent"
                    );
                    slots.push(*slot);
                    value.as_ref()
                }
                written::Action::Evaluate(e) => Some(e),
            };
            if let Some(e) = expr {
                self.expression(e)?;
                if matches!(s.action, written::Action::Evaluate(_))
                    && (whole(&e.ty) || matches!(e.ty, Kind::Mutable(_)))
                {
                    self.result.discards.push(s.site);
                }
            }
        }
        let mut terminal = false;
        let mut result = None;
        if let Some(e) = &scope.tail {
            let site = match scope.enclosure.context("unlocated tail")? {
                Enclosure::Terminal { statement, .. } => {
                    terminal = true;
                    statement
                }
                Enclosure::TailStatement(s) => s,
            };
            self.margins.push((from, site.start));
            statements.push(site);
            from = site.end;
            result = self.expression(e)?;
        }
        // The final edit can terminate a unit tail with a semicolon.
        // There is no reachable edit after an explicit return.
        if !terminal && scope.tail.as_ref().is_none_or(|e| e.ty == Kind::UNIT) {
            self.margins.push((from, block.end - 1));
        }
        ensure!(
            slots.iter().all(|&s| f.bindings[s].scope == block),
            "different declaration block"
        );
        let cut = self.basis.positions.partition_point(|&p| p < block.end);
        self.result.closes.push(Close {
            block,
            statements,
            cut,
            slots,
            outer,
        });
        if let Some(step) = scope.outgoing {
            self.adjust(result, step, cut)?;
        }
        Ok(result)
    }

    // Only a single name, address or further block can supply a
    // mutable pointer. Locate its private reborrows here. The one
    // on the address is immediate, each enclosing one follows its
    // own close (including any destruction there).
    fn expression(&mut self, e: &Expr) -> Result<Option<Id>> {
        match &e.form {
            Form::Block(b) => return self.scope(b, false),
            Form::Borrow {
                source,
                field,
                access,
                forward,
            } => {
                let id = self.address(*source, field.as_ref(), *access, source.token.first)?;
                if let Some(step) = forward {
                    self.adjust(Some(id), *step, id + 1)?;
                }
                return Ok(Some(id));
            }
            Form::Read { source, field } => {
                let at = self
                    .operands
                    .get(&(source.slot, source.token.start))
                    .copied();
                if let Some(member) = field {
                    let i = at.context("missing field operand")?;
                    ensure!(
                        matches!(&self.basis.events[i].action,
                            Action::Read {source: actual, field: Some(selection), ..}
                                if actual == source && selection == member),
                        "wrong field operand"
                    );
                }
                return Ok(at);
            }
            Form::Build { fields, .. } => {
                for field in fields {
                    self.expression(&field.value)?;
                }
            }
            Form::Calculate { args, .. } => {
                for arg in args {
                    self.expression(arg)?;
                }
            }
            Form::Update { value, .. } | Form::Assign { value, .. } => {
                self.expression(value)?;
            }
            Form::Call {
                path,
                definition,
                args,
                text,
            } => {
                for arg in args {
                    self.expression(arg)?;
                }
                let borrowed = args.iter().any(|x| x.ty.is_reference());
                let id = self.call(e, *path, definition, borrowed)?;
                let arity = args.len() + usize::from(text.is_some());
                ensure!(
                    matches!(&self.basis.events[id].action,
                    Action::Call { format: None, args, .. } if args.len() == arity),
                    "wrong ordinary call"
                );
                return Ok(Some(id));
            }
            Form::Format {
                path,
                definition,
                args,
                format,
            } => {
                let mut fields = Vec::with_capacity(args.len());
                let mut packed = false;
                for (arg, at) in format_sites(args, e.ungrouped) {
                    let id = match arg {
                        FormatInput::Address { source, field } => {
                            packed |= field.is_some()
                                && self.basis.f.bindings[source.slot].members.is_empty();
                            let through = field.is_some()
                                && reference(&self.basis.f.bindings[source.slot].ty);
                            self.address(
                                *source,
                                field.as_ref(),
                                history::Access {
                                    kind: history::BorrowKind::Shared,
                                    through,
                                },
                                at.last,
                            )?
                        }
                        FormatInput::Scalar(x) => {
                            ensure!(!packed, "packed field loan before computed input");
                            ensure!(
                                scalar(&x.ty) && matches!(x.form, Form::Call { .. }),
                                "wrong format result"
                            );
                            self.expression(x)?.context("missing scalar producer")?
                        }
                    };
                    ensure!(
                        self.basis.positions[id] == at.end,
                        "wrong format operand position"
                    );
                    fields.push(id);
                }
                let id = self.call(e, *path, definition, !args.is_empty())?;
                ensure!(
                    fields.windows(2).all(|p| p[0] < p[1]) && fields.last().is_none_or(|&k| k < id),
                    "format address order"
                );
                let Action::Call {
                    format: Some(shape),
                    args: inputs,
                    ..
                } = &self.basis.events[id].action
                else {
                    bail!("missing format tuple")
                };
                ensure!(
                    shape == format
                        && inputs.len() == fields.len()
                        && inputs
                            .iter()
                            .zip(fields)
                            .all(|(arg, k)| *arg == Input::From(k)),
                    "wrong format argument"
                );
                return Ok(Some(id));
            }
            Form::Share { source, field } => {
                let access = history::Access {
                    through: true,
                    kind: history::BorrowKind::Shared,
                };
                return self
                    .address(*source, field.as_ref(), access, source.token.first)
                    .map(Some);
            }
            Form::Load { .. } | Form::Literal(_) => {}
        }
        Ok(None)
    }

    // Match calls in evaluation order, including scalar producers
    // which can leave no separate result mark. Consume each once.
    fn call(&mut self, e: &Expr, path: Site, definition: &str, complete: bool) -> Result<Id> {
        let id = self.calls.pop_front().context("missing call")?;
        let events = self.basis.events;
        ensure!(
            matches!(&events[id].action,
                Action::Call { path: p, definition: d, result, .. }
                if *p == path && d == definition && *result == e.ty)
                && self.basis.positions[id] == e.site.end,
            "wrong call at written expression"
        );
        let completed =
            id > 0 && matches!(events[id - 1].action, Action::Complete { call } if call == id);
        ensure!(completed == complete, "wrong call completion");
        if completed {
            ensure!(
                events[id - 1].row == e.ungrouped.last
                    && self.basis.positions[id - 1] == self.basis.positions[id],
                "wrong call completion"
            );
        }
        Ok(id)
    }

    fn address(
        &self,
        name: written::Place,
        member: Option<&history::Selection>,
        kind: history::Access,
        dot: usize,
    ) -> Result<Id> {
        let id = *self
            .operands
            .get(&(name.slot, name.token.start))
            .context("missing address")?;
        let event = &self.basis.events[id];
        let ignored =
            kind.through && matches!(self.basis.f.bindings[name.slot].ty, Kind::Shared(_));
        let correct = match &event.action {
            Action::Borrow {
                source,
                field,
                access,
                ..
            } => !ignored && *source == name && field.as_ref() == member && *access == kind,
            Action::Read {
                source,
                field,
                mode: history::Mode::Share,
                ..
            } => {
                ignored
                    && kind.kind == history::BorrowKind::Shared
                    && *source == name
                    && field.as_ref() == member
            }
            _ => false,
        };
        ensure!(correct && event.row == dot, "wrong address or borrow dot");
        Ok(id)
    }

    fn adjust(&mut self, id: Option<Id>, step: Forwarding, cut: Id) -> Result<()> {
        let id = id.context("missing adjusted operand")?;
        ensure!(id < cut, "adjustment before operand");
        let Forwarding { kind, storage } = step;
        self.result
            .forwarded
            .entry(id)
            .or_default()
            .push(Forward { kind, storage, cut });
        Ok(())
    }
}
