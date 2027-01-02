//! Find a place to start a statement by intersecting two sets of
//! bytes. The lexer supplies starts of lines outside tokens. The
//! typed syntax supplies the margins of complete items. Neither set
//! alone suffices, even in a block which emits no instructions.
//! For adjacent items on a row their shared margin supplies
//! exactly one byte, just past the first item's final token.
use super::*;
use written::{Enclosure, Expr, Form, Forwarding, Scope};

pub(super) struct Break {
    pub first: usize,
    pub last: usize,
    pub cut: Id,
    pub inline: Option<usize>,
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
    operands: BTreeMap<usize, Id>,
    writes: BTreeMap<usize, Site>,
    result: Syntax,
}

impl Basis<'_> {
    pub(super) fn syntax(&self, file: &File) -> Result<Syntax> {
        ensure!(
            self.positions.len() == self.events.len() && self.positions.is_sorted(),
            "missing or unordered positions"
        );
        let mut operands = BTreeMap::new();
        for (i, e) in self.events.iter().enumerate() {
            if let Action::Borrow { source, .. } | Action::Read { source, .. } = e.action {
                operands.insert(source.token.start, i);
            }
        }
        let mut scan = Scan {
            basis: self,
            margins: vec![],
            operands,
            writes: BTreeMap::new(),
            result: Syntax::default(),
        };
        scan.scope(&self.f.body, true)?;
        scan.lines(file)?;
        for event in self.events {
            let (token, why) = match event.action {
                Action::Write { target, rhs, .. } | Action::Store { target, rhs, .. } => {
                    ensure!(
                        scan.writes.get(&target.token.start) == Some(&rhs)
                            && file.lines.partition_point(|&n| n < rhs.end) == rhs.last,
                        "wrong right operand"
                    );
                    // A let can receive a tail directly before the
                    // initializer closes. A later assignment cannot.
                    if target.token == self.f.bindings[target.slot].token {
                        continue;
                    }
                    (target.token, "wrong assignment date")
                }
                Action::Read {
                    source,
                    mode: Mode::Update,
                    ..
                }
                | Action::Load {
                    source,
                    implicit: true,
                    ..
                } => (source.token, "early read of update target"),
                Action::Inspect { slot, .. } => (
                    self.f.bindings[slot].token,
                    "inspection before the end of the initializer",
                ),
                _ => continue,
            };
            ensure!(
                scan.writes
                    .get(&token.start)
                    .is_some_and(|rhs| rhs.last == event.row),
                why
            );
        }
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
                    if let Some(e) = value {
                        self.writes.insert(f.bindings[*slot].token.start, e.site);
                    }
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
                access,
                forward,
            } => {
                let id = self.address(*source, *access, source.token.first)?;
                if let Some(step) = forward {
                    self.adjust(Some(id), *step, id + 1)?;
                }
                return Ok(Some(id));
            }
            Form::Read(p) => return Ok(self.operands.get(&p.token.start).copied()),
            Form::Build { fields, .. } => {
                for field in fields {
                    self.expression(&field.value)?;
                }
            }
            Form::Calculate { args, .. } | Form::Call { args, .. } => {
                for arg in args {
                    self.expression(arg)?;
                }
            }
            Form::Update { value, target, .. } | Form::Assign { value, target, .. } => {
                let rhs = match &e.form {
                    Form::Assign { rhs, .. } => *rhs,
                    _ => value.site,
                };
                ensure!(
                    rhs.end == e.ungrouped.end
                        && rhs.start <= value.site.start
                        && rhs.end >= value.site.end,
                    "incomplete right operand"
                );
                self.writes.insert(target.place.token.start, rhs);
                self.expression(value)?;
            }
            Form::Format { args, .. } => {
                for &source in args {
                    self.address(source, history::Access::SHARED, e.ungrouped.last)?;
                }
            }
            Form::Share(_) | Form::Load(_) | Form::Literal(_) => {}
        }
        Ok(None)
    }

    fn address(&self, name: written::Place, kind: history::Access, dot: usize) -> Result<Id> {
        let id = *self
            .operands
            .get(&name.token.start)
            .context("missing address")?;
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
