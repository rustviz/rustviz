//! Find a place to start a statement by intersecting two sets of
//! bytes. The lexer supplies starts of lines outside tokens. The
//! typed syntax supplies the margins of complete items. Neither set
//! alone suffices, even in a block which emits no instructions.
use super::*;
use written::FormatInput;
use written::{Enclosure, Expr, Form, Forwarding, Scope};
mod arms;
mod calls;
mod operands;
mod order;
use order::At;

pub(super) struct Break {
    pub first: usize,
    pub last: usize,
    pub cut: Id,
}

#[derive(Default)]
pub(super) struct Syntax {
    pub turns: Vec<history::Turn>,
    pub closes: Vec<Close>,
    pub discards: Vec<(Site, Kind)>,
    pub slices: BTreeSet<Id>,
    pub recipients: BTreeMap<Id, Option<Id>>,
    pub breaks: Vec<Break>,
    pub forwarded: BTreeMap<Id, Vec<Forward>>,
}

struct Scan<'a> {
    basis: &'a Basis<'a>,
    program: &'a declarations::Program,
    margins: Vec<(usize, usize)>,
    owners: Vec<(Id, bool, Site)>,
    endings: std::collections::VecDeque<Id>,
    operations: std::iter::Enumerate<std::slice::Iter<'a, Event>>,
    front: Id,
    temporary: Option<Id>,
    next_temporary: Slot,
    result: Syntax,
}

impl Basis<'_> {
    pub(super) fn syntax(&self, file: &File, program: &declarations::Program) -> Result<Syntax> {
        ensure!(
            self.positions.len() == self.events.len() && self.positions.is_sorted(),
            "missing or unordered positions"
        );
        let mut scan = Scan {
            basis: self,
            program,
            margins: vec![],
            owners: vec![],
            endings: self
                .events
                .iter()
                .enumerate()
                .filter_map(|(i, e)| matches!(e.action, Action::EndTemporary { .. }).then_some(i))
                .collect(),
            operations: self.events.iter().enumerate(),
            front: 0,
            temporary: None,
            next_temporary: self.f.bindings.len(),
            result: Syntax::default(),
        };
        for slot in 0..self.f.parameters {
            scan.need(At::Enter(slot))?;
        }
        let result = scan.scope(&self.f.body, true)?;
        if self.f.result != Kind::UNIT || result.is_some() {
            let k = scan.need(At::Return)?;
            if reference(&self.f.result) {
                scan.deliver(result, k)?;
            }
        }
        ensure!(
            scan.endings.is_empty() && scan.owners.is_empty(),
            "extra temporary"
        );
        ensure!(scan.temporary.is_none(), "undiscarded temporary");
        ensure!(scan.next().is_none(), "extra operation on selected way");
        ensure!(
            scan.result.turns.len() == self.via.len(),
            "extra choice in word"
        );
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
            from = s.complete.end;
            let base = self.owners.len();
            match &s.action {
                written::Action::Let { slot, value } => {
                    let b = &f.bindings[*slot];
                    ensure!(b.declared == s.site, "different declaration extent");
                    slots.push(*slot);
                    if let Some(e) = value {
                        let supplied = self.expression(e)?;
                        let installed = self.need(At::Write(written::Place {
                            slot: *slot,
                            token: b.token,
                        }))?;
                        if reference(&b.ty) || matches!(e.form, Form::Element(_)) {
                            self.deliver(supplied, installed)?;
                        }
                        if b.ty.has_lifetimes() {
                            self.need(At::Inspect(*slot))?;
                        }
                    } else {
                        self.need(At::Empty(*slot))?;
                    }
                }
                written::Action::Evaluate(e) => {
                    let result = self.expression(e)?;
                    self.recipient(result, None)?;
                    let discarded = if let Some(owner) = self.temporary.take() {
                        ensure!(e.ty == Kind::UNIT, "borrowed temporary outside statement");
                        Some((owner, Kind::STRING))
                    } else if whole(&e.ty) || matches!(e.ty, Kind::Mutable(_)) {
                        Some((result.context("missing statement result")?, e.ty.clone()))
                    } else {
                        None
                    };
                    if let Some((value, ty)) = discarded {
                        let destroy = drops(&ty);
                        if !destroy {
                            self.ends(base, s.complete)?;
                        }
                        let at = self
                            .need(At::Discard { value, destroy })
                            .context("result without a consumer")?;
                        ensure!(
                            self.basis.positions[at] == s.site.end
                                && self.basis.events[at].row == s.site.last,
                            "wrong end of discarded result"
                        );
                        self.next_temporary += usize::from(destroy);
                        self.result.discards.push((s.site, ty));
                    }
                }
            }
            self.ends(base, s.complete)?;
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
            let base = self.owners.len();
            result = self.expression(e)?;
            if let Some(after) = self.ends(base, site)? {
                // Equal bytes can also belong to the closing brace.
                // A delayed unit can still arrive there.
                for event in self.basis.events[after..].iter().take(
                    self.basis.positions[after..]
                        .iter()
                        .take_while(|&&p| p == site.end)
                        .count(),
                ) {
                    ensure!(
                        matches!(
                            event.action,
                            Action::Drop {
                                cause: history::Cause::Exit(_),
                                ..
                            } | Action::Retire { .. }
                        ) || e.ty == Kind::UNIT
                            && matches!(event.action, Action::Write { .. } | Action::Return { .. }),
                        "early tail destruction"
                    );
                }
            }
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
            // A function's final reborrow is part of delivering
            // the operand, before Return. In an inner block the
            // adjustment follows its closing operations.
            self.adjust(result, step, if outer { self.front } else { cut })?;
        }
        Ok(result)
    }

    // The operation producing a result is needed at a test or
    // adjustment. Constants have no operation, including the unit of
    // an assignment. No value or slot state is evaluated here.
    fn expression(&mut self, e: &Expr) -> Result<Option<Id>> {
        let value = match &e.form {
            Form::Block(b) => return self.scope(b, false),
            Form::Choose {
                test,
                arms,
                negated,
            } => return self.select(e, test, negated.unwrap_or(test.site), arms),
            Form::Mention {
                source,
                pattern,
                body,
            } => {
                self.need(At::Mention(*source, *pattern))?;
                return self.expression(body);
            }
            Form::Borrow {
                source,
                access,
                forward,
            } => {
                let id = self.address(*source, *access, source.token.first)?;
                if let Some(step) = forward {
                    self.adjust(Some(id), *step, id + 1)?;
                }
                id
            }
            Form::Read(p) | Form::Share(p) => {
                let k = self.need(At::Read(*p))?;
                let Action::Read { mode, .. } = &self.basis.events[k].action else {
                    unreachable!()
                };
                ensure!(
                    !matches!(mode, Mode::Field(_))
                        && matches!(mode, Mode::Share) == matches!(e.form, Form::Share(_)),
                    "wrong address copy"
                );
                k
            }
            Form::FieldAddress { source, field } => self.projected(*source, field)?,
            Form::Element(call) => return self.expression(call),
            Form::Slice(value) => {
                let k = self.expression(value)?.context("missing slice producer")?;
                ensure!(
                    e.ty == Kind::STR
                        && value.ty == Kind::Shared(Ground::String)
                        && self.result.slices.insert(k),
                    "wrong String adjustment"
                );
                k
            }
            Form::BorrowTemporary(value) => {
                let k = self.expression(value)?.context("missing temporary owner")?;
                ensure!(
                    self.temporary.replace(k).is_none() && value.ty == Kind::STRING,
                    "extra temporary owner"
                );
                let place = written::Place {
                    slot: self.next_temporary,
                    token: e.site,
                };
                let id = self.address(place, history::Access::SHARED, self.basis.events[k].row)?;
                ensure!(
                    matches!(self.basis.events[id].action,Action::Borrow{receipt,..} if receipt==k),
                    "wrong temporary receipt"
                );
                id
            }
            Form::Load(p) => self.need(At::Load(*p))?,
            Form::Lend { .. } => self.temporary_input(e)?,
            Form::Build { .. } | Form::Calculate { .. } => self.product_or_calculation(e)?,
            Form::Call { .. } => self.application(e)?,
            Form::Update { target, value, .. } => {
                self.expression(value)?;
                self.need(if target.through {
                    At::Load(target.place)
                } else {
                    At::Read(target.place)
                })?;
                self.need(At::Compute(e.site))?;
                self.store(*target)?;
                return Ok(None);
            }
            Form::Assign { target, value } => {
                let supplied = self.operand(value)?;
                let installed = self.store(*target)?;
                if reference(&value.ty) || matches!(value.form, Form::Element(_)) {
                    self.deliver(supplied, installed)?;
                }
                return Ok(None);
            }
            Form::Format { .. } => self.formatting(e)?,
            Form::Literal(_) => return Ok(None),
        };
        Ok(Some(value))
    }

    fn address(&mut self, name: written::Place, kind: history::Access, dot: usize) -> Result<Id> {
        let id = self.need(At::Address(name))?;
        let event = &self.basis.events[id];
        ensure!(
            matches!(event.action,Action::Borrow{source,access,..} if source==name && access==kind)
                && event.row == dot,
            "wrong address or borrow dot"
        );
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
