//! Find a place to start a statement by intersecting two sets of
//! bytes. The lexer supplies starts of lines outside tokens. The
//! typed syntax supplies the margins of complete items. Neither set
//! alone suffices, even in a block which emits no instructions.
use super::*;
mod operands;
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
    producers: VecDeque<Id>,
    owners: Vec<(Id, bool, Site)>,
    result: Syntax,
}

impl Basis<'_> {
    pub(super) fn syntax(&self, file: &File) -> Result<Syntax> {
        ensure!(
            self.positions.len() == self.events.len() && self.positions.is_sorted(),
            "missing or unordered positions"
        );
        let producers = self
            .events
            .iter()
            .enumerate()
            .filter_map(|(i, e)| operands::produces(&e.action).then_some(i))
            .collect();
        let mut scan = Scan {
            basis: self,
            margins: vec![],
            producers,
            owners: vec![],
            result: Syntax::default(),
        };
        scan.scope(&self.f.body, true)?;
        ensure!(scan.producers.is_empty(), "extra operand");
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

    fn scope(&mut self, scope: &Scope, outer: bool) -> Result<Input> {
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
                let base = self.owners.len();
                let input = self.expression(e)?;
                let discard = matches!(s.action, written::Action::Evaluate(_))
                    && (whole(&e.ty) || matches!(e.ty, Kind::Mutable(_)));
                let count = self.owners.len() - base;
                if let Some(after) = self.ends(base, s.site)? {
                    let before = after - count - 1;
                    match &s.action {
                        written::Action::Let { slot, .. } => {
                            ensure!(
                                matches!(self.basis.events[before].action,
                                Action::Write{target,..} if target.slot==*slot)
                                    || matches!(self.basis.events[before].action,Action::Inspect{slot:s,..} if s==*slot),
                                "early temporary end"
                            );
                        }
                        _ if discard && drops(&e.ty) => {
                            ensure!(
                                matches!(self.basis.events[before].action,Action::Drop{value,cause:history::Cause::Discard}
                                 if input==Input::From(value)),
                                "wrong drop order"
                            );
                        }
                        _ if discard => {
                            ensure!(
                                matches!(self.basis.events.get(after).map(|e|&e.action),Some(Action::Unused{value})
                                if input==Input::From(*value)),
                                "wrong unused result order"
                            );
                        }
                        _ => {}
                    }
                }
                if discard {
                    self.result.discards.push(s.site);
                }
            }
        }
        let mut terminal = false;
        let mut result = Input::Constant;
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
            let Input::From(id) = result else {
                bail!("missing adjusted operand")
            };
            self.adjust(id, step, cut)?;
        }
        Ok(result)
    }

    fn adjust(&mut self, id: Id, step: Forwarding, cut: Id) -> Result<()> {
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
