//! Find a place to start a statement by intersecting two sets of
//! bytes. The lexer supplies starts of lines outside tokens. The
//! typed syntax supplies the margins of complete items. Neither set
//! alone suffices, even in a block which emits no instructions.
use super::*;
use written::{Enclosure, Expr, Form, Forwarding, Outgoing, Scope};
mod arms;
mod order;
use order::At;

pub(super) struct Break {
    pub first: usize,
    pub last: usize,
    pub cut: Id,
    pub byte: usize,
}

#[derive(Default)]
pub(super) struct Syntax {
    pub departure: Option<history::Departure>,
    pub turns: Vec<history::Turn>,
    pub closes: Vec<Close>,
    pub discards: Vec<(Site, Kind)>,
    pub breaks: Vec<Break>,
    pub boundaries: Vec<(usize, Break)>,
    pub forwarded: BTreeMap<Id, Vec<Forward>>,
}

struct Scan<'a> {
    basis: &'a Basis<'a>,
    margins: Vec<(usize, usize)>,
    operations: std::iter::Enumerate<std::slice::Iter<'a, Event>>,
    front: Id,
    result: Syntax,
}

impl Basis<'_> {
    fn cut(&self, test: impl Fn(&usize) -> bool) -> Id {
        self.part.first + self.positions[self.part.first..].partition_point(test)
    }

    pub(super) fn syntax(&self, file: &File) -> Result<Syntax> {
        ensure!(
            self.positions.len() == self.events.len()
                && self.part.first <= self.events.len()
                && self.positions[self.part.first..].is_sorted(),
            "missing or unordered positions"
        );
        let mut scan = Scan {
            basis: self,
            margins: vec![],
            operations: self.events.iter().enumerate(),
            front: 0,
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
            scan.need(At::Return)?;
        }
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
        if self.basis.f.iteration.is_some() {
            let row = |byte| file.lines.partition_point(|&p| p <= byte);
            for &(from, before) in &self.margins {
                self.result.boundaries.push((
                    before,
                    Break {
                        byte: from,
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
                while margins.next_if(|&(_, to)| to < p).is_some() {}
                let Some(&(from, _)) = margins.peek() else {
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
        if let Some(items) = f
            .iteration
            .as_ref()
            .filter(|s| s.body == block)
            .and_then(|s| s.items)
        {
            let slot = f
                .bindings
                .iter()
                .position(|b| b.token == items.binding)
                .context("unknown item")?;
            let receipt = self.need(At::Write(written::Place {
                slot,
                token: items.binding,
            }))?;
            ensure!(
                matches!(self.basis.events[receipt].action, Action::Write { input: Input::From(k), .. }
                if k+1 == receipt && matches!(self.basis.events[k].action, Action::Next {site} if site == items.head)),
                "item from a different selection"
            );
            slots.push(slot);
        }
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
                    let written::Action::Evaluate(e) = &s.action else {
                        bail!("no loop at recorded header")
                    };
                    if part.entry == 0 {
                        self.margins.push((from, s.site.start));
                        self.setup(e)?;
                        return Ok(None);
                    }
                    ensure!(e.site == header.expression, "wrong while expression");
                    self.expression(e)?;
                    if part.to.is_some() {
                        return Ok(None);
                    }
                    from = s.complete.end;
                    continue;
                }
            }
            self.margins.push((from, s.site.start));
            from = s.complete.end;
            match &s.action {
                written::Action::Let { slot, value } => {
                    let b = &f.bindings[*slot];
                    ensure!(b.declared == s.site, "different declaration extent");
                    slots.push(*slot);
                    if let Some(e) = value {
                        self.expression(e)?;
                        self.need(At::Write(written::Place {
                            slot: *slot,
                            token: b.token,
                        }))?;
                        if reference(&b.ty) {
                            self.need(At::Inspect(*slot))?;
                        }
                    } else {
                        self.need(At::Empty(*slot))?;
                    }
                }
                written::Action::Evaluate(e) => {
                    let result = self.expression(e)?;
                    if whole(&e.ty) || matches!(e.ty, Kind::Mutable(_)) {
                        let at = self.need(At::Discard {
                            value: result.context("missing statement result")?,
                            destroy: drops(&e.ty),
                        })?;
                        ensure!(
                            self.basis.positions[at] == s.site.end
                                && self.basis.events[at].row == s.site.last,
                            "wrong end of discarded result"
                        );
                        self.result.discards.push((s.site, e.ty.clone()));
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
                self.margins.push((from, site.start));
            }
            if header && part.entry == 0 {
                self.setup(e)?;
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
            self.margins.push((from, block.end - 1));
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
            self.adjust(result, step, cut)?;
        }
        Ok(result)
    }

    // Setup is before the cut. Its inputs are absent on every return.
    fn setup(&mut self, e: &Expr) -> Result<()> {
        let Some(items) = self.basis.f.iteration.as_ref().and_then(|s| s.items) else {
            return Ok(());
        };
        let Form::Choose { test, .. } = &e.form else {
            bail!("no iteration test")
        };
        let Form::Next { setup } = &test.form else {
            bail!("no iterator")
        };
        let mut supplied = vec![];
        for arg in setup {
            supplied.push(match self.expression(arg)? {
                None => Input::Constant,
                Some(id) if matches!(self.basis.events[id].action, Action::Compute { .. }) => {
                    Input::Computed(id)
                }
                Some(id) => Input::From(id),
            });
        }
        let install = self.need(At::Iterate(items.head))?;
        ensure!(
            matches!(&self.basis.events[install].action, Action::Iterate { source, args, .. }
            if *source == items.source && *args == supplied),
            "different iterator inputs"
        );
        Ok(())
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
            Form::Next { .. } => self.need(At::Next(e.site))?,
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
                    end: self.basis.cut(|&at| at < s.body.end),
                });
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
            Form::Read(p) | Form::Share(p) => self.need(At::Read(*p))?,
            Form::Load(p) => self.need(At::Load(*p))?,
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
            Form::Call { path, args, .. } => {
                for arg in args {
                    self.operand(arg)?;
                }
                if args.iter().any(|a| reference(&a.ty)) {
                    self.need(At::Complete)?;
                }
                self.need(At::Call(*path))?
            }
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
                if matches!(value.form, Form::Choose { .. }) && reference(&value.ty) {
                    self.delivered(value, Some(value.site))?;
                } else {
                    self.operand(value)?;
                }
                self.store(*target)?;
                return Ok(None);
            }
            Form::Format { path, args, .. } => {
                for &source in args {
                    self.address(source, history::Access::SHARED, e.ungrouped.last)?;
                }
                if !args.is_empty() {
                    self.need(At::Complete)?;
                }
                self.need(At::Call(*path))?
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
