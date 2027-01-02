//! Find a place to start a statement by intersecting two sets of
//! bytes. The lexer supplies starts of lines outside tokens. The
//! typed syntax supplies the margins of complete items. Neither set
//! alone suffices, even in a block which emits no instructions.
//! For adjacent items on a row their shared margin supplies
//! exactly one byte, just past the first item's final token.
use super::*;
use written::{Enclosure, Expr, Form, Forwarding, Outgoing, Scope};
mod arms;
mod order;
use order::At;

pub(super) struct Break {
    pub first: usize,
    pub last: usize,
    pub cut: Id,
    pub inline: Option<usize>,
}

#[derive(Default)]
pub(super) struct Syntax {
    pub turns: Vec<history::Turn>,
    pub closes: Vec<Close>,
    pub discards: Vec<(Site, Kind)>,
    pub breaks: Vec<Break>,
    pub forwarded: BTreeMap<Id, Vec<Forward>>,
}

struct Scan<'a> {
    file: &'a File,
    basis: &'a Basis<'a>,
    margins: Vec<(usize, usize)>,
    operations: std::iter::Enumerate<std::slice::Iter<'a, Event>>,
    front: Id,
    result: Syntax,
}

impl Basis<'_> {
    pub(super) fn syntax(&self, file: &File) -> Result<Syntax> {
        ensure!(
            self.positions.len() == self.events.len() && self.positions.is_sorted(),
            "missing or unordered positions"
        );
        let mut scan = Scan {
            file,
            basis: self,
            margins: vec![],
            operations: self.events.iter().enumerate(),
            front: 0,
            result: Syntax::default(),
        };
        for slot in 0..self.f.parameters {
            scan.need(At::Enter(slot))?;
        }
        let result = scan.scope(&self.f.body, true, None)?;
        if self.f.result != Kind::UNIT || result.is_some() {
            scan.need(At::Return)?;
        }
        ensure!(scan.next().is_none(), "extra operation on selected way");
        ensure!(
            scan.result.turns.len() == self.via.len(),
            "extra choice in word"
        );
        scan.lines(file)?;
        for block in &scan.result.closes {
            for pair in block.statements.windows(2) {
                let row = pair[0].last;
                if row == pair[1].first {
                    let p = pair[0].end;
                    ensure!(p <= pair[1].start, "overlapping item extents");
                    scan.result.breaks.push(Break {
                        first: row,
                        last: row,
                        inline: Some(p),
                        cut: self.positions.partition_point(|&at| at <= p),
                    });
                }
            }
        }
        scan.result.breaks.sort_by_key(|g| (g.first, g.inline));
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
                    inline: None,
                    cut,
                });
            }
        }
        Ok(())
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
        for s in &scope.statements {
            self.margins.push((from, s.site.start));
            statements.push(s.site);
            from = s.complete.end;
            match &s.action {
                written::Action::Let { slot, value } => {
                    let b = &f.bindings[*slot];
                    ensure!(b.declared == s.site, "different declaration extent");
                    slots.push(*slot);
                    if let Some(e) = value {
                        self.expression(e)?;
                        self.need(At::Write(
                            written::Place {
                                slot: *slot,
                                token: b.token,
                            },
                            e.site,
                        ))?;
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
            let delivery = delay.or_else(|| scope.outgoing.map(|_| block));
            result = self.delivered(e, delivery)?;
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
        if let Some(Outgoing::Reborrow(step)) = scope.outgoing {
            self.adjust(result, step, cut)?;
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
            Form::Read(p) | Form::Share(p) => self.need(At::Read(*p))?,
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
                ensure!(value.site.end == e.ungrouped.end, "incomplete update");
                self.expression(value)?;
                let read = self.need(if target.through {
                    At::Load(target.place, target.place.token.end)
                } else {
                    At::Read(target.place)
                })?;
                ensure!(
                    self.basis.events[read].row == value.site.last,
                    "early read of update target"
                );
                self.need(At::Compute(e.site))?;
                self.store(*target, value.site)?;
                return Ok(None);
            }
            Form::Assign { target, value, rhs } => {
                ensure!(
                    rhs.end == e.ungrouped.end
                        && rhs.start <= value.site.start
                        && rhs.end >= value.site.end,
                    "incomplete right operand"
                );
                if matches!(value.form, Form::Choose { .. }) && reference(&value.ty) {
                    self.delivered(value, Some(value.site))?;
                } else {
                    self.operand(value)?;
                }
                self.store(*target, *rhs)?;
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
