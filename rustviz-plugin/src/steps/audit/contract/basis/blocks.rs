//! Find a place to start a statement by intersecting two sets of
//! bytes. The lexer supplies starts of lines outside tokens. The
//! typed syntax supplies the margins of complete items. Neither set
//! alone suffices, even in a block which emits no instructions.
//! For adjacent items on a row their shared margin supplies
//! exactly one byte, just past the first item's final token.
use super::*;
use written::{Enclosure, Expr, Form, Forwarding, Outgoing, Scope};
mod arms;
mod calls;
mod order;
use order::At;

pub(super) struct Break {
    pub first: usize,
    pub last: usize,
    pub cut: Id,
    pub inline: Option<usize>,
    pub byte: usize,
}

#[derive(Default)]
pub(super) struct Syntax {
    pub method_arity: BTreeMap<Id, usize>,
    pub departure: Option<history::Departure>,
    pub turns: Vec<history::Turn>,
    pub closes: Vec<Close>,
    pub discards: Vec<(Site, Kind)>,
    pub slices: BTreeSet<Id>,
    pub recipients: BTreeMap<Id, Option<Id>>,
    pub breaks: Vec<Break>,
    pub boundaries: Vec<(usize, Break)>,
    pub forwarded: BTreeMap<Id, Vec<Forward>>,
}

struct Scan<'a> {
    file: &'a File,
    basis: &'a Basis<'a>,
    program: &'a declarations::Program,
    margins: Vec<(usize, usize, Option<usize>)>,
    operations: std::iter::Enumerate<std::slice::Iter<'a, Event>>,
    front: Id,
    temporary: Option<Id>,
    next_temporary: Slot,
    result: Syntax,
}

impl Basis<'_> {
    fn cut(&self, test: impl Fn(&usize) -> bool) -> Id {
        self.part.first + self.positions[self.part.first..].partition_point(test)
    }

    pub(super) fn syntax(&self, file: &File, program: &declarations::Program) -> Result<Syntax> {
        ensure!(
            self.positions.len() == self.events.len()
                && self.part.first <= self.events.len()
                && self.positions[self.part.first..].is_sorted(),
            "missing or unordered positions"
        );
        let mut scan = Scan {
            file,
            basis: self,
            program,
            margins: vec![],
            operations: self.events.iter().enumerate(),
            front: 0,
            temporary: None,
            next_temporary: self.f.bindings.len(),
            result: Syntax::default(),
        };
        if self.part.entry == 0 {
            for slot in 0..self.f.parameters {
                scan.need(At::Enter(slot))?;
            }
        } else {
            if self.part.first > 0 {
                scan.operations.nth(self.part.first - 1);
            }
            scan.front = self.part.first;
        }
        let result = scan.scope(&self.f.body, true, None)?;
        if self.part.to.is_none() && (self.f.result != Kind::UNIT || result.is_some()) {
            let k = scan.need(At::Return)?;
            if reference(&self.f.result) {
                scan.deliver(result, k)?;
            }
        }
        ensure!(scan.temporary.is_none(), "undiscarded temporary");
        ensure!(scan.next().is_none(), "extra operation on selected way");
        ensure!(
            scan.result.turns.len() == self.via.len(),
            "extra choice in word"
        );
        scan.lines(file)?;
        scan.result.breaks.sort_by_key(|g| (g.first, g.inline));
        Ok(scan.result)
    }
}

impl Scan<'_> {
    // Record the left item while walking the selected piece. A
    // prefix can finish without closing its outer block, and a
    // resumed close includes items already paid in that prefix.
    fn margin(&mut self, from: usize, before: usize, left: Option<Site>) -> Result<()> {
        let row = self.file.lines.partition_point(|&p| p <= before);
        let inline = left.filter(|s| s.last == row).map(|s| s.end);
        if let Some(p) = inline {
            ensure!(from <= p && p <= before, "overlapping item extents");
            self.result.breaks.push(Break {
                first: row,
                last: row,
                inline,
                byte: p,
                cut: self.basis.cut(|&at| at <= p),
            });
        }
        self.margins.push((from, before, inline));
        Ok(())
    }

    fn lines(&mut self, file: &File) -> Result<()> {
        // Inspect one token stream for the entire body, including
        // nested blocks. The newline must belong to whitespace.
        let body = self.basis.f.body.block;
        let text = fragment(file, body).context("missing body")?;
        self.margins.sort_unstable();
        if self.basis.f.iteration.is_some() {
            let row = |byte| file.lines.partition_point(|&p| p <= byte);
            for &(from, before, inline) in &self.margins {
                self.result.boundaries.push((
                    before,
                    Break {
                        byte: from,
                        inline,
                        first: row(from) + 1,
                        last: row(before),
                        cut: self.basis.cut(|&p| p <= from),
                    },
                ));
            }
        }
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
                while margins.next_if(|&(_, to, _)| to < p).is_some() {}
                let Some(&(from, _, _)) = margins.peek() else {
                    return Ok(());
                };
                if p <= from {
                    continue;
                }
                let cut = self.basis.cut(|&point| point < p);
                if let Some(prev) = self.result.breaks.last_mut() {
                    if prev.last + 1 == row && prev.cut == cut && file.lines[prev.last - 1] > from {
                        prev.last = row;
                        continue;
                    }
                }
                self.result.breaks.push(Break {
                    byte: p,
                    first: row,
                    last: row,
                    inline: None,
                    cut,
                });
            }
        }
        Ok(())
    }

    fn abandoned(&self, block: Site) -> bool {
        self.result.departure.is_some_and(|d| {
            block.start > d.target.start && block.start < d.site.start && d.site.end <= block.end
        })
    }

    fn scope(&mut self, scope: &Scope, outer: bool, delay: Option<Site>) -> Result<Option<Id>> {
        let block = scope.block;
        let f = self.basis.f;
        let mut slots = if outer {
            (0..f.parameters).collect()
        } else {
            Vec::new()
        };
        let mut statements = Vec::new();
        let mut from = block.start + 1;
        let crossing = f.iteration.as_ref().filter(|_| outer);
        let part = self.basis.part;
        for s in &scope.statements {
            if self.abandoned(block) {
                break;
            }
            statements.push(s.site);
            if let Some(header) = crossing {
                if s.site.start < header.statement.start && part.entry != 0 {
                    // The close after a skip includes the whole
                    // outer frame, even its earlier declarations.
                    if let written::Action::Let { slot, .. } = s.action {
                        slots.push(slot);
                    }
                    from = s.complete.end;
                    continue;
                }
                if s.site == header.statement {
                    if part.entry == 0 {
                        self.margin(from, s.site.start, statements.iter().rev().nth(1).copied())?;
                        return Ok(None);
                    }
                    let written::Action::Evaluate(e) = &s.action else {
                        bail!("no while at recorded header")
                    };
                    ensure!(e.site == header.expression, "wrong while expression");
                    self.expression(e)?;
                    if part.to.is_some() {
                        return Ok(None);
                    }
                    from = s.complete.end;
                    continue;
                }
            }
            self.margin(from, s.site.start, statements.iter().rev().nth(1).copied())?;
            from = s.complete.end;
            match &s.action {
                written::Action::Let { slot, value } => {
                    let b = &f.bindings[*slot];
                    ensure!(b.declared == s.site, "different declaration extent");
                    slots.push(*slot);
                    if let Some(e) = value {
                        let supplied = self.expression(e)?;
                        let installed = self.need(At::Write(
                            written::Place {
                                slot: *slot,
                                token: b.token,
                            },
                            e.site,
                        ))?;
                        // A simple let receives the value directly. A
                        // surrounding group can still delay inspection.
                        if matches!(
                            e.form,
                            Form::Read(_)
                                | Form::Share(_)
                                | Form::Borrow { .. }
                                | Form::Call { .. }
                                | Form::Element(_)
                                | Form::Load(_)
                                | Form::FieldAddress { .. }
                        ) {
                            let source = supplied.context("direct receipt without a supplier")?;
                            ensure!(
                                matches!(self.basis.events[installed].action, Action::Write { input: Input::From(id), .. } if id == source)
                                    && self.basis.events[source].row
                                        == self.basis.events[installed].row,
                                "wrong direct receipt"
                            );
                        }
                        if reference(&b.ty) || matches!(e.form, Form::Element(_)) {
                            self.deliver(supplied, installed)?;
                        }
                        if reference(&b.ty) {
                            let id = self.need(At::Inspect(*slot))?;
                            ensure!(
                                self.basis.events[id].row == e.site.last,
                                "inspection before the end of the initializer"
                            );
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
        }
        let mut terminal = false;
        let mut result = None;
        if let Some(e) = scope.tail.as_ref().filter(|_| !self.abandoned(block)) {
            let site = match scope.enclosure.context("unlocated tail")? {
                Enclosure::Terminal { statement, .. } => {
                    terminal = true;
                    statement
                }
                Enclosure::TailStatement(s) => s,
            };
            let header = crossing.is_some_and(|s| s.statement == site);
            if !header || part.entry == 0 {
                self.margin(from, site.start, statements.last().copied())?;
            }
            if header && part.entry == 0 {
                return Ok(None);
            }
            statements.push(site);
            from = site.end;
            let delivery = delay.or_else(|| scope.outgoing.map(|_| block));
            result = self.delivered(e, delivery)?;
            if header && part.to.is_some() {
                return Ok(None);
            }
        }
        // The final edit can terminate a unit tail with a semicolon.
        // There is no reachable edit after an explicit return.
        if !terminal
            && !self.abandoned(block)
            && scope.tail.as_ref().is_none_or(|e| e.ty == Kind::UNIT)
        {
            self.margin(from, block.end - 1, None)?;
        }
        ensure!(
            slots.iter().all(|&s| f.bindings[s].scope == block),
            "different declaration block"
        );
        let cut = self.basis.cut(|&p| p < block.end);
        self.result.closes.push(Close {
            block,
            statements,
            cut,
            slots,
            outer,
        });
        if let Some(Outgoing::Reborrow(step)) = scope.outgoing {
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
        self.delivered(e, None)
    }

    // A delayed address is received at the outermost adjustment,
    // or at a separate assignment. The other statements in a block
    // still have their own destinations.
    fn delivered(&mut self, e: &Expr, delay: Option<Site>) -> Result<Option<Id>> {
        let value = match &e.form {
            Form::Break | Form::Continue => {
                let s = self
                    .basis
                    .f
                    .iteration
                    .as_ref()
                    .context("no enclosing loop")?;
                ensure!(
                    (if matches!(e.form, Form::Break) {
                        s.breaks.contains(&e.site)
                    } else {
                        s.continues.contains(&e.site)
                    }) && s.in_body(e.site.start)
                        && self.result.departure.is_none(),
                    "bad jump"
                );
                let first = self.basis.cut(|&at| at <= e.site.start);
                self.boundary(first, None)?;
                self.result.departure = Some(history::Departure {
                    site: e.site,
                    target: s.keyword,
                    first,
                    end: first,
                });
                // Count the ends of blocks and tests around this
                // token. A drop that closes anything else is later.
                let ends = self.basis.events[first..]
                    .iter()
                    .take_while(|e| {
                        let block = match e.action {
                            Action::Drop {
                                cause: Cause::Exit(slot),
                                ..
                            }
                            | Action::Retire { slot } => self.basis.f.bindings[slot].scope,
                            Action::Drop {
                                cause: Cause::Test { completed, .. },
                                ..
                            } => completed,
                            _ => return false,
                        };
                        self.abandoned(block)
                    })
                    .count();
                if let Some(d) = &mut self.result.departure {
                    d.end = first + ends;
                }
                return Ok(None);
            }
            Form::Block(b) => return self.scope(b, false, delay),
            Form::Choose {
                test,
                arms,
                negated,
                outgoing,
            } => {
                return self.select(
                    e,
                    test,
                    negated.unwrap_or(test.site),
                    arms,
                    *outgoing,
                    delay,
                )
            }
            Form::Mention {
                source,
                pattern,
                body,
            } => {
                self.need(At::Mention(*source, *pattern))?;
                return body.as_ref().map_or(Ok(None), |b| self.expression(b));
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
                ensure!(self.basis.events[k].row == p.token.first, "wrong read date");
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
            Form::Load(p) => {
                let id = self.need(At::Load(*p, e.ungrouped.end))?;
                ensure!(
                    self.basis.events[id].row == e.ungrouped.last,
                    "wrong dereference row"
                );
                id
            }
            Form::Build { fields, .. } => {
                for field in fields {
                    self.expression(&field.value)?;
                }
                self.need(At::Build(e.site))?
            }
            Form::Calculate { args, .. } => {
                for arg in args {
                    self.expression(arg)?;
                }
                self.need(At::Compute(e.site))?
            }
            Form::Call { .. } => self.application(e)?,
            Form::Update { target, value, op } => {
                ensure!(value.site.end == e.ungrouped.end, "incomplete update");
                let right = self.operand(value)?;
                let read = self.need(if target.through {
                    At::Load(target.place, target.place.token.end)
                } else {
                    At::Read(target.place)
                })?;
                ensure!(
                    self.basis.events[read].row == value.site.last,
                    "early read of update target"
                );
                let operation = self.need(At::Compute(e.site))?;
                let installed = self.store(*target, value.site)?;
                ensure!(
                    matches!(&self.basis.events[operation].action,
                    Action::Compute { operator, args, .. }
                    if operator == op && args.as_slice() == [Input::From(read), self.input(right)]),
                    "wrong update operands"
                );
                ensure!(
                    matches!(&self.basis.events[installed].action,
                    Action::Write { input, .. } | Action::Store { input, .. }
                    if *input == Input::Computed(operation)),
                    "wrong update result"
                );
                return Ok(None);
            }
            Form::Assign { target, value, rhs } => {
                ensure!(
                    rhs.end == e.ungrouped.end
                        && rhs.start <= value.site.start
                        && rhs.end >= value.site.end,
                    "incomplete right operand"
                );
                let supplied = if matches!(value.form, Form::Choose { .. }) && reference(&value.ty)
                {
                    self.delivered(value, Some(value.site))?
                } else {
                    self.operand(value)?
                };
                let installed = self.store(*target, *rhs)?;
                if reference(&value.ty) || matches!(value.form, Form::Element(_)) {
                    self.deliver(supplied, installed)?;
                } else {
                    let (Action::Write { input, .. } | Action::Store { input, .. }) =
                        &self.basis.events[installed].action
                    else {
                        bail!("missing assignment")
                    };
                    ensure!(*input == self.input(supplied), "wrong assignment supplier");
                }
                return Ok(None);
            }
            Form::Format {
                path,
                definition,
                args,
                format,
            } => {
                let mut actual = Vec::new();
                for &source in args {
                    let k = self.address(source, history::Access::SHARED, e.ungrouped.last)?;
                    actual.push(Input::From(k));
                }
                if !args.is_empty() {
                    self.need(At::Complete)?;
                }
                let k = self.need(At::Call(*path))?;
                ensure!(
                    matches!(&self.basis.events[k].action,Action::Call{path:_,definition:name,args:inputs,result,requires,slice_of:None,range:None,format:Some(read)}
                    if name==definition && inputs==&actual && *result==e.ty && requires.is_empty() && read==format),
                    "wrong formatting call"
                );
                k
            }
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
