//! Give each transfer its destination and each drop its own place on
//! a dot. This pass has no coordinates or compiler queries.
use super::{model::*, *};
use crate::steps::words::{temporary, Claim, Exit, Hidden, To};
use crate::steps::written::{Form, Place};
use history::{Action::*, Cause, Input, Mode, State};

fn path(file: &File, site: Site) -> String {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let text = file.snippet(site);
    let mut name = String::new();
    let mut at = 0;
    for t in tokenize(text, FrontmatterAllowed::No) {
        let end = at + t.len as usize;
        if !matches!(
            t.kind,
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. }
        ) {
            let word = &text[at..end];
            name.push_str(if word == "as" { " as " } else { word });
        }
        at = end;
    }
    name
}

// Destruction happens at the semicolon or the closing brace.
fn last_byte(s: Site) -> Site {
    Site {
        first: s.last,
        start: s.end - 1,
        ..s
    }
}

fn held(f: &Function, slot: Slot) -> Brush {
    if f.bindings.get(slot).is_some_and(|b| b.mutable) {
        Brush::Full
    } else {
        Brush::Double
    }
}

#[derive(Clone, Copy)]
enum Destination {
    Store(Id, Place),
    Argument(Id),
    Calculation,
    Caller,
    Temporary(Slot),
    Unused,
}

struct Book<'a> {
    f: &'a Function,
    h: &'a History,
    body: Body,
    to: Vec<Destination>,
}

pub(super) fn body(
    file: &File,
    lines: &Lines,
    owner: u32,
    heading: Site,
    f: &Function,
    h: &History,
) -> Body {
    let mut b = Body {
        owner,
        instance: None,
        top: heading.first,
        bottom: f.body.block.last,
        columns: vec![],
        tokens: vec![],
        calls: BTreeMap::new(),
        intervals: (0..f.bindings.len()).map(|_| vec![]).collect(),
        moments: vec![],
    };
    for (slot, var) in f.bindings.iter().enumerate() {
        let label = var.label.clone();
        let mut heading = vec![Word::new(
            Fact::Heading(slot),
            Claim::Heading(label.clone(), var.ty),
            var.token,
        )];
        if !var.mutable {
            heading.push(Word::new(
                Fact::Fixed(slot),
                Claim::Fixed(label.clone()),
                var.token,
            ));
        }
        // Only the previously selected column changes visibility.
        // Within one frame the older name never comes back.
        if let Some(old) = f.bindings[..slot].iter().rposition(|v| {
            v.name == var.name
                && v.declared.end <= var.declared.start
                && var.declared.start < v.scope.end
        }) {
            let restore = (var.scope != f.bindings[old].scope).then_some(var.scope.last);
            b.columns[old].hidden.push((var.declared.last, restore));
        }
        b.columns.push(Column {
            label,
            heading,
            hidden: vec![],
        });
        b.tokens.push((var.token, Port::Column(slot)));
    }

    // A consumer occurs after the operation that supplies it, sometimes
    // many steps after. Record the relation once, then walk in producer order.
    let mut to = vec![Destination::Unused; h.events.len()];
    let mut last_write = vec![None; f.bindings.len()];
    let mut dropped = vec![None; f.bindings.len()];
    for (id, e) in h.events.iter().enumerate() {
        match &e.action {
            // The implicit copy shares its single token with the write.
            Read {
                mode: Mode::Update, ..
            } => {}
            Read { source, .. } => b.tokens.push((source.token, Port::Column(source.slot))),
            Compute { args, .. } => {
                for arg in args {
                    if let Input::From(k) = arg {
                        to[*k] = Destination::Calculation;
                    }
                }
            }
            Call {
                path: site, args, ..
            } => {
                b.calls.insert(id, (path(file, *site), *site));
                b.tokens.push((*site, Port::Function(id)));
                for arg in args {
                    if let Input::From(i) = arg {
                        to[*i] = Destination::Argument(id);
                    }
                }
            }
            Write { target, input } => {
                if let Input::From(i) = input {
                    to[*i] = Destination::Store(id, *target);
                }
                last_write[target.slot] = Some(id);
                if target.token != f.bindings[target.slot].token {
                    b.tokens.push((target.token, Port::Column(target.slot)));
                }
            }
            Return {
                input: Input::From(i),
            } => to[*i] = Destination::Caller,
            Drop {
                cause: Cause::Exit(slot),
                ..
            } => dropped[*slot] = Some(id),
            Drop {
                value,
                cause: Cause::Discard,
            } => {
                let slot = b.columns.len();
                let label = temporary(Kind::String, slot - f.bindings.len() + 1);
                to[*value] = Destination::Temporary(slot);
                b.columns.push(Column {
                    label,
                    heading: vec![],
                    hidden: vec![],
                });
                b.intervals.push(vec![]);
            }
            _ => {}
        }
    }
    for (i, gap) in h.gaps.iter().enumerate() {
        for (&slot, answer) in gap.active.iter().zip(&gap.slots) {
            let var = &f.bindings[slot];
            let name = var.label.clone();
            let claim = if let Some(by) = answer.hidden_by {
                let value = match answer.state {
                    State::Full(_) => Hidden::Full,
                    State::Empty => Hidden::Empty,
                    State::Moved(id) => Hidden::Moved(lines.number(h.events[id].row)),
                };
                Claim::Shadow {
                    name,
                    value,
                    spelling: var.spelling.clone(),
                    by: f.bindings[by].label.clone(),
                }
            } else {
                match answer.state {
                    State::Full(_) if var.ty == Kind::String => Claim::Owns(name),
                    State::Full(_) => Claim::Holds(name, var.ty),
                    State::Empty => Claim::Empty(name),
                    State::Moved(id) => Claim::Lost {
                        name,
                        line: lines.number(h.events[id].row),
                        refilled: last_write[slot].is_some_and(|n| n >= gap.cut),
                    },
                }
            };
            let mut word = Word::new(Fact::Gap(i, slot), claim, var.token);
            if let Some(by) = answer.hidden_by {
                word = word.also(f.bindings[by].token);
            }
            let brush = if answer.hidden_by.is_some() && matches!(answer.state, State::Full(_)) {
                Brush::Hidden
            } else if answer.exclusive {
                Brush::Full
            } else if answer.read {
                Brush::Double
            } else {
                Brush::Missing
            };
            b.intervals[slot].push(Interval {
                first: gap.first,
                last: gap.last,
                brush,
                word,
            });
        }
    }
    let mut book = Book { f, h, body: b, to };
    book.events(lines, &dropped);
    book.group_results();
    book.body
}

impl Book<'_> {
    fn named(&self, slot: Slot, word: Word, after: Brush) -> Dot {
        Dot {
            slot,
            installs: false,
            words: vec![word],
            drop: None,
            after: Some(after),
        }
    }

    fn destination(&self, receiver: Destination) -> (Port, To, Option<Site>) {
        match receiver {
            Destination::Store(_, p) => (
                Port::Column(p.slot),
                To::Named(self.body.columns[p.slot].label.clone()),
                Some(p.token),
            ),
            Destination::Temporary(slot) => (
                Port::Column(slot),
                To::Named(self.body.columns[slot].label.clone()),
                None,
            ),
            Destination::Argument(i) => {
                let (name, site) = &self.body.calls[&i];
                (Port::Function(i), To::Named(name.clone()), Some(*site))
            }
            Destination::Caller => (Port::Caller, To::Caller, None),
            Destination::Unused | Destination::Calculation => unreachable!("no transfer"),
        }
    }

    fn receipt(&self, write: Id, target: Place, word: Word) -> Dot {
        let slot = target.slot;
        let mut dot = self.named(slot, word, held(self.f, slot));
        dot.installs = true;
        if let Some(prev) = write.checked_sub(1) {
            if let Drop {
                cause: Cause::Replace(_),
                ..
            } = self.h.events[prev].action
            {
                let old = Claim::Replaced(self.body.columns[slot].label.clone());
                dot.words
                    .insert(0, Word::new(Fact::Event(prev), old, target.token));
                dot.drop = Some(prev);
            }
        }
        dot
    }

    fn transfer(
        &mut self,
        row: usize,
        from: Port,
        to: Port,
        moved: bool,
        word: Word,
        dots: Vec<Dot>,
    ) {
        let sign = match (from, to) {
            (Port::Function(id), _) | (_, Port::Function(id)) => {
                let (name, site) = &self.body.calls[&id];
                let bare = Word::new(Fact::Function(id), Claim::Function(name.clone()), *site);
                Some(Sign {
                    call: id,
                    words: vec![bare],
                })
            }
            _ => None,
        };
        let arrow = Some(Arrow {
            from,
            to,
            moved,
            word,
        });
        self.body.moments.push(Moment {
            row,
            dots,
            arrow,
            signs: sign.into_iter().collect(),
        });
    }

    // Only consecutive events can share a sign. A later argument
    // can install another value before this call returns.
    fn forward(&mut self, id: Id, row: usize, word: Word) {
        if let Some(m) = self.body.moments.last_mut().filter(|m| {
            m.row == row
                && m.arrow.as_ref().is_some_and(|a| {
                    a.to == Port::Function(id)
                        && matches!(a.word.fact, Fact::Event(k) if k + 1 == id)
                })
        }) {
            let incoming = m.arrow.as_ref().unwrap().word.clone();
            m.signs[0].words = vec![incoming, word];
        } else {
            let mut m = Moment::dots(row, vec![]);
            m.signs.push(Sign {
                call: id,
                words: vec![word],
            });
            self.body.moments.push(m);
        }
    }

    // Group only a chain of consecutive results on one row.
    // Moving a free sign over an intervening event could delay
    // the first argument until after a write in a later argument.
    fn group_results(&mut self) {
        let mut anchor = BTreeMap::new();
        let moments = &mut self.body.moments;
        for i in (0..moments.len()).rev() {
            let m = &mut moments[i];
            let Some(call) = m.signs.first().map(|s| s.call) else {
                continue;
            };
            let key = (call, m.row);
            if let Some(a) = &m.arrow {
                if a.from == Port::Function(call) {
                    anchor.insert(key, i);
                }
                continue;
            }
            let Destination::Argument(consumer) = self.to[call] else {
                unreachable!()
            };
            if let Some(&at) = anchor
                .get(&(consumer, m.row))
                // Even an exit with no destructor has its own dot.
                .filter(|_| consumer == call + 1 && self.h.closes.iter().all(|c| c.cut != consumer))
            {
                let sign = m.signs.pop().unwrap();
                moments[at].signs.push(sign);
                anchor.insert(key, at);
            } else {
                anchor.insert(key, i);
            }
        }
        moments.retain(|m| m.arrow.is_some() || !m.signs.is_empty() || !m.dots.is_empty());
    }

    fn supply(&mut self, id: Id, from: Port, token: Site, ty: Kind) {
        let row = self.h.events[id].row;
        let moved = ty == Kind::String;
        let receiver = self.to[id];
        if matches!(receiver, Destination::Calculation) {
            return;
        }
        // An argument transfer still has its own sign. A final
        // call returning () needs no additional result or arrow.
        if ty == Kind::Unit
            && matches!(from, Port::Function(_))
            && matches!(receiver, Destination::Caller)
        {
            return;
        }
        if let Destination::Unused = receiver {
            if let Port::Column(slot) = from {
                let claim = Claim::UnusedCopy(self.body.columns[slot].label.clone());
                let dot = self.named(
                    slot,
                    Word::new(Fact::Event(id), claim, token),
                    held(self.f, slot),
                );
                self.body.moments.push(Moment::dots(row, vec![dot]));
            }
            return;
        }
        let (dest, to, site) = self.destination(receiver);
        let claim = match from {
            Port::Column(s) => {
                let name = self.body.columns[s].label.clone();
                if moved {
                    Claim::Move(name, to)
                } else {
                    Claim::Copy(name, to)
                }
            }
            Port::Function(i) if moved => Claim::Result(self.body.calls[&i].0.clone(), to),
            Port::Function(_) => match to {
                To::Caller => Claim::Return(ty),
                To::Named(name) => Claim::Assigned(name, ty),
            },
            _ => unreachable!("only reads and calls supply a pending result"),
        };
        let mut word = Word::new(Fact::Event(id), claim, token);
        if let Some(site) = site {
            word = word.also(site);
        }
        if let (Port::Function(_), Port::Function(_)) = (from, dest) {
            if moved {
                self.forward(id, row, word);
            }
            return;
        }
        let mut dots = vec![];
        if let Port::Column(s) = from {
            if from != dest {
                let brush = if moved {
                    Brush::Missing
                } else {
                    held(self.f, s)
                };
                dots.push(self.named(s, word.clone(), brush));
            }
        }
        match receiver {
            Destination::Store(write, p) => dots.push(self.receipt(write, p, word.clone())),
            Destination::Temporary(s) => dots.push(self.named(s, word.clone(), Brush::Double)),
            _ => {}
        }
        self.transfer(row, from, dest, moved, word, dots);
    }

    fn events(&mut self, lines: &Lines, dropped: &[Option<Id>]) {
        let f = self.f;
        let h = self.h;
        let mut discarded = f.discards.iter().map(|&s| last_byte(s));
        let mut closes = h.closes.iter().peekable();
        for id in 0..=h.events.len() {
            while let Some(end) = closes.next_if(|end| end.cut == id) {
                let mut dots = vec![];
                for &slot in &end.slots {
                    let reason = match h.exit[slot] {
                        State::Moved(k) => Exit::Moved(lines.number(h.events[k].row)),
                        _ if dropped[slot].is_some() => Exit::Dropped,
                        _ => Exit::Plain,
                    };
                    let claim = Claim::Leaves(f.bindings[slot].label.clone(), reason);
                    dots.push(Dot {
                        slot,
                        installs: false,
                        words: vec![Word::new(Fact::End(slot), claim, last_byte(end.block))],
                        drop: dropped[slot],
                        after: None,
                    });
                }
                self.body.moments.push(Moment::dots(end.block.last, dots));
            }
            let Some(e) = h.events.get(id) else { break };
            let row = e.row;
            let fact = Fact::Event(id);
            let dot = match &e.action {
                Enter { slot } => {
                    let var = &f.bindings[*slot];
                    let word =
                        Word::new(fact, Claim::Parameter(var.label.clone(), var.ty), var.token);
                    let dot = self.named(*slot, word.clone(), held(f, *slot));
                    self.transfer(
                        row,
                        Port::Caller,
                        Port::Column(*slot),
                        var.ty == Kind::String,
                        word,
                        vec![dot],
                    );
                    continue;
                }
                Empty { slot } => {
                    let var = &f.bindings[*slot];
                    let word = Word::new(fact, Claim::Empty(var.label.clone()), var.token);
                    self.named(*slot, word, Brush::Missing)
                }
                Read { source, .. } => {
                    self.supply(
                        id,
                        Port::Column(source.slot),
                        source.token,
                        f.bindings[source.slot].ty,
                    );
                    continue;
                }
                Call { path, result, .. } => {
                    self.supply(id, Port::Function(id), *path, *result);
                    continue;
                }
                Write {
                    target,
                    input: Input::Constant | Input::Computed(_),
                } => {
                    let var = &f.bindings[target.slot];
                    let word = Word::new(
                        fact,
                        Claim::Assigned(var.label.clone(), var.ty),
                        target.token,
                    );
                    self.receipt(id, *target, word)
                }
                Drop {
                    value,
                    cause: Cause::Discard,
                } => {
                    let Destination::Temporary(slot) = self.to[*value] else {
                        unreachable!("discard has a column")
                    };
                    let end = Claim::TemporaryEnd(slot - f.bindings.len() + 1);
                    let token = discarded
                        .next()
                        .expect("each unkept String ends at a statement");
                    Dot {
                        slot,
                        installs: false,
                        words: vec![Word::new(fact, end, token)],
                        drop: Some(id),
                        after: None,
                    }
                }
                Return {
                    input: Input::Constant | Input::Computed(_),
                } => {
                    let result = f.body.result().expect("explicit result");
                    let site = match result.form {
                        Form::Literal(site) => site,
                        Form::Calculate { .. } => result.site,
                        _ => unreachable!("value without a named source"),
                    };
                    let word = Word::new(fact, Claim::Return(f.result), site);
                    self.transfer(row, Port::Literal, Port::Caller, false, word, vec![]);
                    continue;
                }
                // The supplying transfer, replacement dot or closing
                // dot already accounts for these instructions.
                Compute { .. } | Write { .. } | Return { .. } | Drop { .. } => continue,
            };
            self.body.moments.push(Moment::dots(row, vec![dot]));
        }
    }
}
