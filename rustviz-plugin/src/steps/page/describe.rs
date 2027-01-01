//! Give each transfer its destination and each drop its own place on
//! a dot. This pass has no coordinates or compiler queries.
mod construction;
mod results;

use super::{model::*, *};
use crate::steps::words::{
    temporary, BorrowKind, Change, Claim, Exit, Hidden, Referent, Restriction, To,
};
use crate::steps::written::{Form, Place};
use history::{Action::*, Cause, Holder, Input, Loss, Mode, Origin, State};

fn path(file: &File, site: Site, f: &Function) -> String {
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
    // A binding is not in scope in its own initializer. A call there
    // can have exactly its name. Use the same label throughout the body.
    let symbol = name.strip_prefix("r#").unwrap_or(&name);
    if rustc_lexer::is_ident(symbol) {
        let identity = rustc_parse::lexer::nfc_normalize(symbol);
        if f.bindings.iter().any(|v| v.name == identity.as_str()) {
            name.push_str("()");
        }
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

// A result can require several owners, with different first conflicts.
// On equal dates the conflict list retains the order of the issues.
fn lost_issue(reference: &history::Reference, loss: Loss) -> Id {
    reference
        .conflicts
        .iter()
        .find_map(|&(issue, cause)| (cause == loss).then_some(issue))
        .expect("cause of a lost reference")
}

// A reference keeps the same supplier. Its column can nevertheless
// become unusable at a dot on a different column, even within a row.
fn invalidated(h: &History, slot: Slot) -> Option<Fact> {
    let reference = h.shared.references.values().find(|r| r.slot == slot)?;
    Some(match reference.lost? {
        Loss::Close(owner) => Fact::End(owner),
        Loss::Move(id) | Loss::Borrow(id) => Fact::Event(id),
        Loss::Activation(call) => {
            let issue = lost_issue(reference, Loss::Activation(call));
            let owner = h.shared.loans[&issue].owner;
            let release=h.shared.ends.iter().position(|e|
                h.shared.loans[&e.issue].owner==owner &&
                matches!(e.by, Holder::Argument{call: c,..} if c==call) &&
                matches!(h.events[e.issue].action,Borrow{access,..} if access.kind==BorrowKind::Reserved)
            ).expect("a reservation has one end");
            Fact::Release(release)
        }
        Loss::Replace(id) => match h.events[id].action {
            Write {
                input: Input::From(k),
                ..
            } => Fact::Event(k),
            _ => Fact::Event(id),
        },
    })
}

fn argument(h: &History, operand: Id) -> Site {
    match h.events[operand].action {
        Read { source, .. } | Borrow { source, .. } => source.token,
        Call { path, .. } => path,
        _ => unreachable!("saved reference operand"),
    }
}

fn last_use(f: &Function, h: &History, end: Id) -> Site {
    match h.events[end].action {
        Read { source, .. } => source.token,
        Write { target, .. } => target.token,
        Inspect { slot, .. } => f.bindings[slot].token,
        Complete { call } => {
            let Call { path, .. } = h.events[call].action else {
                unreachable!()
            };
            path
        }
        _ => unreachable!("last demand for a local reference"),
    }
}

impl Book<'_> {
    fn explanation(
        &self,
        lines: &Lines,
        gap_id: usize,
        slot: Slot,
        answer: &history::Answer,
    ) -> Word {
        let (f, h, body) = (self.f, self.h, &self.body);
        let var = &f.bindings[slot];
        let name = var.label.clone();
        let mut links = vec![];
        let hidden = answer.hidden_by.map(|by| {
            let selected = &f.bindings[by];
            links.push(selected.token);
            (var.spelling.clone(), selected.label.clone())
        });
        let claim = if let Some(loss) = answer.invalid {
            let State::Full(receipt) = answer.state else {
                unreachable!()
            };
            let reference = &h.shared.references[&receipt];
            let origin = reference.origin;
            let k = lost_issue(reference, loss);
            let owner = &f.bindings[h.shared.loans[&k].owner];
            let (cause, row, site) = match loss {
                Loss::Move(i) => {
                    let Read { source, .. } = h.events[i].action else {
                        unreachable!()
                    };
                    (Change::Move, h.events[i].row, source.token)
                }
                Loss::Replace(i) => {
                    let target = h.events[i..]
                        .iter()
                        .find_map(|e| match e.action {
                            Write { target, .. } => Some(target),
                            _ => None,
                        })
                        .expect("a replacement has an installation");
                    (Change::Assignment, target.token.first, target.token)
                }
                Loss::Close(_) => (Change::End, owner.scope.last, last_byte(owner.scope)),
                Loss::Borrow(i) => (Change::Borrow, h.events[i].row, argument(h, i)),
                Loss::Activation(i) => {
                    let (method, site) = &body.calls[&i];
                    (
                        Change::Activation {
                            method: method.clone(),
                            at: lines.number(site.first),
                        },
                        h.events[i - 1].row,
                        *site,
                    )
                }
            };
            let Borrow { source, .. } = h.events[k].action else {
                unreachable!()
            };
            let via = if let Origin::Result(id) = origin {
                let call = self.via(origin, &mut links).expect("result supplier");
                Some((call, self.result_owners(id)))
            } else {
                None
            };
            for &other in origin.issues(&h.shared.results) {
                if other != k {
                    links.push(argument(h, other));
                }
            }
            links.extend([owner.token, source.token, site]);
            Claim::Invalid {
                mutable: var.mutable,
                via,
                name,
                owner: owner.label.clone(),
                cause,
                line: lines.number(row),
                hidden,
            }
        } else if !answer.demands.is_empty() {
            let mut last = 0;
            let mut holders = Vec::new();
            let mut restriction = Restriction {
                replace: answer.assign,
                ..Default::default()
            };
            let mut calls = std::collections::BTreeSet::new();
            let mut named = std::collections::BTreeSet::new();
            for d in &answer.demands {
                last = last.max(self.until[&d.issue]);
                let Borrow { access, .. } = h.events[d.issue].action else {
                    unreachable!()
                };
                restriction.through = access.through;
                let label = match d.by {
                    Holder::Named { slot: s, receipt } => {
                        if !named.insert(s) {
                            continue;
                        }
                        links.push(f.bindings[s].token);
                        let mut name = f.bindings[s].label.clone();
                        let origin = h.shared.references[&receipt].origin;
                        if let Some(call) = self.via(origin, &mut links) {
                            name.push_str(&format!(" (from {call})"));
                        }
                        name
                    }
                    Holder::Argument { operand, call } => {
                        let (name, site) = &body.calls[&call];
                        links.extend([argument(h, operand), *site]);
                        if !calls.insert(call) {
                            continue;
                        }
                        name.clone()
                    }
                };
                if access.kind == BorrowKind::Shared {
                    holders.push(label);
                } else {
                    restriction.mutable = Some((label, access.kind));
                }
            }
            if hidden.is_none() {
                links.push(last_use(f, h, last));
            }
            Claim::Borrowed {
                restriction,
                owner: name,
                holders,
                several: answer
                    .demands
                    .iter()
                    .any(|d| d.issue != answer.demands[0].issue),
                until: lines.number(h.events[last].row),
                hidden,
            }
        } else if let Some((spelling, by)) = hidden {
            let value = match answer.state {
                State::Full(_) => Hidden::Full,
                State::Empty => Hidden::Empty,
                State::Moved(id) => Hidden::Moved(lines.number(h.events[id].row)),
            };
            Claim::Shadow {
                name,
                value,
                spelling,
                by,
            }
        } else {
            match answer.state {
                State::Full(receipt) if var.ty.is_reference() => {
                    let target = match h.shared.references[&receipt].origin {
                        Origin::Issue(id) => {
                            let owner = &f.bindings[h.shared.loans[&id].owner];
                            links.push(owner.token);
                            if var.ty == Kind::STR {
                                Referent::LocalSlice(owner.label.clone())
                            } else {
                                Referent::Local(owner.label.clone())
                            }
                        }
                        Origin::Parameter(s) => {
                            links.push(f.bindings[s].token);
                            let (Kind::Shared(kind) | Kind::Mutable(kind)) = &var.ty else {
                                unreachable!()
                            };
                            Referent::External(kind.clone())
                        }
                        Origin::Literal => Referent::Literal,
                        origin @ Origin::Result(k) => {
                            let call = self.via(origin, &mut links).unwrap();
                            if var.ty == Kind::STR
                                && matches!(h.events[k].action,Call{ref result,..} if *result!=Kind::STR)
                            {
                                Referent::ResultSlice(call)
                            } else {
                                Referent::Result(call)
                            }
                        }
                    };
                    if var.ty.is_mutable_reference() {
                        Claim::MutableReference(name, target)
                    } else {
                        Claim::Reference(name, target)
                    }
                }
                State::Full(_) => Claim::Full(name, var.ty.clone()),
                State::Empty => Claim::Empty(name),
                State::Moved(id) => Claim::Lost {
                    name,
                    line: lines.number(h.events[id].row),
                    mutable: var.mutable,
                },
            }
        };
        links.into_iter().fold(
            Word::new(Fact::Gap(gap_id, slot), claim, var.token),
            Word::also,
        )
    }
}

#[derive(Clone, Copy)]
enum Destination {
    Store(Id, Place),
    Argument(Id),
    Field(Id, usize),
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
    builds: BTreeMap<Id, construction::Mount>,
    until: BTreeMap<Id, Id>,
    // Which existing arrow can explain an unused reference result?
    unused: BTreeMap<Id, Fact>,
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
        branches: None,
    };
    for (slot, var) in f.bindings.iter().enumerate() {
        let label = var.label.clone();
        let mut heading = vec![Word::new(
            Fact::Heading(slot),
            Claim::Heading(label.clone(), var.ty.clone()),
            var.token,
        )];
        if !var.mutable {
            heading.push(Word::new(
                Fact::Fixed(slot),
                if var.ty.is_mutable_reference() {
                    Claim::FixedReference(label.clone())
                } else {
                    Claim::Fixed(label.clone())
                },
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
            invalid: invalidated(h, slot),
            hidden: vec![],
        });
        b.tokens.push((var.token, Port::Column(slot)));
    }

    // A consumer occurs after the operation that supplies it, sometimes
    // many steps after. Record the relation once, then walk in producer order.
    let mut to = vec![Destination::Unused; h.events.len()];
    let mut dropped = vec![None; f.bindings.len()];
    for (id, e) in h.events.iter().enumerate() {
        match &e.action {
            // The implicit copy shares its single token with the write.
            Read {
                mode: Mode::Update, ..
            } => {}
            Read { source, .. } | Borrow { source, .. } => {
                // The capture is a tooltip range inside a string.
                // Its source is one literal, never a styled name.
                let capture = h.shared.arguments.get(&id).is_some_and(|w| {
                    let Call {
                        format: Some(shape),
                        ..
                    } = &h.events[w.call].action
                    else {
                        return false;
                    };
                    shape
                        .template
                        .is_some_and(|s| s.start <= source.token.start && source.token.end <= s.end)
                });
                // A borrowed call result has no variable token.
                if !capture && source.slot < f.bindings.len() {
                    b.tokens.push((source.token, Port::Column(source.slot)))
                }
            }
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
                b.calls.insert(id, (path(file, *site, f), *site));
                b.tokens.push((*site, Port::Function(id)));
                for arg in args {
                    if let Input::From(i) = arg {
                        to[*i] = Destination::Argument(id);
                    }
                }
            }
            Build { fields, .. } => {
                for (n, field) in fields.iter().enumerate() {
                    if let history::Element::Produced(k) = field.element {
                        to[k] = Destination::Field(id, n);
                    }
                }
            }
            Write { target, input } => {
                if let Input::From(i) = input {
                    to[*i] = Destination::Store(id, *target);
                }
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
                let label = temporary(
                    h.supplied(f, *value).expect("discarded operand"),
                    slot - f.bindings.len() + 1,
                );
                to[*value] = Destination::Temporary(slot);
                b.columns.push(Column {
                    label,
                    heading: vec![],
                    invalid: None,
                    hidden: vec![],
                });
                b.intervals.push(vec![]);
            }
            _ => {}
        }
    }
    let until = h
        .shared
        .ends
        .iter()
        .map(|end| (end.issue, end.after))
        .collect();
    let mut book = Book {
        f,
        h,
        body: b,
        builds: construction::mounts(f, h, &to),
        unused: results::unused(h, &to),
        to,
        until,
    };
    for (i, gap) in h.gaps.iter().enumerate() {
        for (&slot, answer) in gap.active.iter().zip(&gap.slots) {
            let word = book.explanation(lines, i, slot, answer);
            let brush = if answer.invalid.is_some() || answer.demands.iter().any(|d| matches!(h.events[d.issue].action, Borrow { access, .. } if access.kind==BorrowKind::Mutable)) {
                Brush::Missing
            } else if answer.hidden_by.is_some() && matches!(answer.state, State::Full(_)) {
                Brush::Hidden
            } else if answer.exclusive {
                Brush::Full
            } else if answer.read {
                Brush::Double
            } else {
                Brush::Missing
            };
            book.body.intervals[slot].push(Interval {
                first: gap.first,
                last: gap.last,
                brush,
                word,
            });
        }
    }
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
            Destination::Unused | Destination::Calculation | Destination::Field(..) => {
                unreachable!("no ordinary transfer")
            }
        }
    }

    fn replaced(&self, write: Id) -> Option<Id> {
        let previous = write
            .checked_sub(1)
            .and_then(|i| match &self.h.events[i].action {
                Build { shape, .. } if shape.constructor == history::Constructor::Tuple => {
                    i.checked_sub(1)
                }
                _ => Some(i),
            });
        previous.filter(|&p| {
            matches!(
                self.h.events[p].action,
                Drop {
                    cause: Cause::Replace(_),
                    ..
                }
            )
        })
    }

    fn receipt(&self, write: Id, target: Place, word: Word) -> Dot {
        let slot = target.slot;
        let mut dot = self.named(slot, word, held(self.f, slot));
        dot.installs = true;
        if let Some(prev) = self.replaced(write) {
            // The construction arrow already names both the old
            // drop and the incoming result, in that public order.
            if !matches!(
                dot.words[0].claim,
                Claim::Finish {
                    to: crate::steps::words::Delivery::Replace(_),
                    ..
                }
            ) {
                let old = Claim::Replaced(
                    self.body.columns[slot].label.clone(),
                    self.f.bindings[slot].ty.clone(),
                );
                dot.words
                    .insert(0, Word::new(Fact::Event(prev), old, target.token));
            }
            dot.drop = Some(prev);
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
        let signs = [from, to]
            .into_iter()
            .filter_map(|port| {
                let caption = match port {
                    Port::Function(id) if self.unused.get(&id) == Some(&word.fact) => {
                        // This sign still dates its arrow. The sentence
                        // describes the disposition of the result.
                        Word {
                            fact: Fact::Function(id),
                            ..self.result_word(id)
                        }
                    }
                    Port::Function(id) => {
                        let (name, site) = &self.body.calls[&id];
                        Word::new(Fact::Function(id), Claim::Function(name.clone()), *site)
                    }
                    Port::Build(..) => return Some(self.build_sign(port, word.clone())),
                    _ => return None,
                };
                Some(Sign {
                    port,
                    words: vec![caption],
                })
            })
            .collect();
        let arrow = Some(Arrow {
            from,
            to,
            moved,
            returns: vec![],
            word,
        });
        self.body.moments.push(Moment {
            row,
            dots,
            arrow,
            signs,
        });
    }

    // Only consecutive events can share a sign. A later argument
    // can install another value before this call returns.
    fn forward(&mut self, id: Id, row: usize, word: Word) {
        if let Some(m) = self.body.moments.last_mut().filter(|m| {
            m.row == row
                && m.arrow.as_ref().is_some_and(|a| {
                    a.to == Port::Function(id)
                        && matches!(a.from, Port::Column(_))
                        && matches!(a.word.fact, Fact::Event(k) if k + 1 == id)
                })
        }) {
            let incoming = m.arrow.as_ref().unwrap().word.clone();
            m.signs[0].words = vec![incoming, word];
        } else {
            let mut m = Moment::dots(row, vec![]);
            m.signs.push(Sign {
                port: Port::Function(id),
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
            if m.construction() {
                continue;
            }
            let Some(Port::Function(call)) = m.signs.first().map(|s| s.port) else {
                continue;
            };
            let key = (call, m.row);
            if let Some(a) = &m.arrow {
                if a.from == Port::Function(call) && !matches!(a.word.fact, Fact::Release(_)) {
                    anchor.insert(key, i);
                }
                continue;
            }
            let Destination::Argument(consumer) = self.to[call] else {
                // An unkept result can receive a forwarded argument.
                anchor.insert(key, i);
                continue;
            };
            if let Some(&at) = anchor
                .get(&(consumer, m.row))
                // Even an exit with no destructor has its own dot.
                .filter(|_| consumer == call + 1 && self.h.departures().all(|c| c.cut != consumer))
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

    fn access(&self, s: Slot, at: (Id, Option<Id>)) -> Brush {
        let mut brush = held(self.f, s);
        for (id, end) in self.h.shared.ends.iter().enumerate() {
            if self.h.shared.loans[&end.issue].owner == s
                && end.issue <= at.0
                && at < (end.after, Some(id))
            {
                let Borrow { access, .. } = self.h.events[end.issue].action else {
                    unreachable!()
                };
                if access.kind == BorrowKind::Mutable {
                    return Brush::Missing;
                }
                brush = Brush::Double;
            }
        }
        brush
    }

    // The final group of addresses and copies can share a return.
    // Count every event back to this issue, including silent results.
    fn join_return(
        &mut self,
        id: Id,
        end: &history::LoanEnd,
        owner: Slot,
        after: Brush,
        still: bool,
    ) -> bool {
        let issue = end.issue;
        let Borrow { access, .. } = self.h.events[issue].action else {
            unreachable!()
        };
        // Show the reservation as a separate phase whenever any
        // other operand intervenes. Do the same for an exclusive
        // loan so its column is already unavailable at that operand.
        if access.kind != BorrowKind::Shared && issue + 1 != end.after {
            return false;
        }
        let row = self.h.events[end.after].row;
        // Even an empty block on this row admits a new statement.
        let between = issue + 1..=end.after;
        if self.h.gaps.iter().any(|g| between.contains(&g.cut))
            || self.h.closes.iter().any(|c| between.contains(&c.cut))
        {
            return false;
        }
        let Holder::Argument { call, .. } = end.by else {
            return false;
        };
        let moments = &mut self.body.moments;
        // Earlier ends at this same return are simultaneous.
        let Some(last) = moments.iter().rposition(|m| {
            let fact = m.dots.first().map(|d| d.words[0].fact);
            !matches!(fact, Some(Fact::Release(i)) if self.h.shared.ends[i].after == end.after)
        }) else {
            return false;
        };
        let Some(first) = (last + 1).checked_sub(end.after - issue) else {
            return false;
        };
        for (i, m) in (issue..end.after).zip(&moments[first..=last]) {
            // Only a direct borrow or a copied variable produces
            // a nonmoving arrow from a column into this very call.
            if m.row != row
                || !m.arrow.as_ref().is_some_and(|a| {
                    a.to == Port::Function(call)
                        && matches!(a.from, Port::Column(_))
                        && !a.moved
                        && matches!(a.word.fact, Fact::Event(k) | Fact::Direct(k, _) if k == i)
                })
            {
                return false;
            }
        }
        moments[last].arrow.as_mut().unwrap().returns.push(owner);
        let m = &mut moments[first];
        let arrow = m.arrow.as_mut().unwrap();
        let both = Fact::Direct(issue, id);
        for word in [&mut arrow.word, &mut m.dots[0].words[0]] {
            let Claim::CallBorrow {
                still: remains,
                joined,
                ..
            } = &mut word.claim
            else {
                unreachable!()
            };
            *remains = still;
            *joined = true;
            word.fact = both;
        }
        // A later argument can read this same owner. Only the last
        // affected dot can restore write access, and only at return.
        let last = moments
            .iter_mut()
            .rev()
            .flat_map(|m| &mut m.dots)
            .find(|d| d.slot == owner)
            .unwrap();
        last.after = Some(after);
        true
    }

    fn release(&mut self, lines: &Lines, id: Id, end: &history::LoanEnd) {
        let issue = end.issue;
        let owner = self.h.shared.loans[&issue].owner;
        let after = self.access(owner, (end.after, Some(id)));
        let direct = matches!(end.by, Holder::Argument { operand, .. } if operand == issue);
        // Test the state after the whole operation. Two arrows on
        // separate tracks can end at the very same return.
        let still = self.h.shared.ends.iter().any(|other| {
            other.issue <= end.after
                && end.after < other.after
                && self.h.shared.loans[&other.issue].owner == owner
        });
        if direct && self.join_return(id, end, owner, after, still) {
            return;
        }
        let label = self.body.columns[owner].label.clone();
        let Borrow { source, access, .. } = self.h.events[issue].action else {
            unreachable!()
        };
        let (from, claim) = match end.by {
            Holder::Named { slot: s, .. } => (
                Port::Column(s),
                Claim::Release {
                    still,
                    last: self.body.columns[s].label.clone(),
                    line: lines.number(self.h.events[end.after].row),
                    owner: label,
                },
            ),
            Holder::Argument { call, .. } => (
                Port::Function(call),
                Claim::Returned {
                    unused: self.unused_result(call, issue),
                    access,
                    still,
                    call: self.body.calls[&call].0.clone(),
                    owner: label,
                },
            ),
        };
        let mut word = Word::new(
            Fact::Release(id),
            claim,
            last_use(self.f, self.h, end.after),
        )
        .also(source.token);
        if let Holder::Argument { call, .. } = end.by {
            for (&arg, w) in &self.h.shared.arguments {
                if w.call == call && w.issues.contains(&issue) {
                    word = word.also(argument(self.h, arg));
                }
            }
        }
        let mut dots = vec![self.named(owner, word.clone(), after)];
        let row = self.h.events[end.after].row;
        match end.by {
            Holder::Named { slot: s, .. } => {
                dots.push(self.named(s, word.clone(), held(self.f, s)))
            }
            // For a direct immutable address the outgoing arrow
            // already states the duration. A separate mutable end
            // shows which call had the exclusive access.
            Holder::Argument { .. } if direct && access.kind == BorrowKind::Shared => {
                self.body.moments.push(Moment::dots(row, dots));
                return;
            }
            _ => {}
        }
        self.transfer(row, from, Port::Column(owner), false, word, dots);
    }

    fn supply(&mut self, id: Id, from: Port, token: Site, ty: &Kind) {
        let row = self.h.events[id].row;
        let moved = ty.moves();
        let receiver = self.to[id];
        if matches!(receiver, Destination::Calculation) {
            return;
        }
        // An argument transfer still has its own sign. A final
        // call returning () needs no additional result or arrow.
        if *ty == Kind::UNIT
            && matches!(from, Port::Function(_))
            && matches!(receiver, Destination::Caller)
        {
            return;
        }
        if let Destination::Unused = receiver {
            match from {
                Port::Column(slot) => {
                    let name = self.body.columns[slot].label.clone();
                    let (claim, after) = if self.h.turns.iter().any(|t| t.input == Input::From(id))
                    {
                        (Claim::Test(name), self.access(slot, (id, None)))
                    } else if moved {
                        (Claim::UnusedMove(name), Brush::Missing)
                    } else {
                        (Claim::UnusedCopy(name), self.access(slot, (id, None)))
                    };
                    let dot = self.named(slot, Word::new(Fact::Event(id), claim, token), after);
                    self.body.moments.push(Moment::dots(row, vec![dot]));
                }
                Port::Function(i) if ty.is_reference() => {
                    if self.unused.contains_key(&i) {
                        return;
                    }
                    let mut m = Moment::dots(row, vec![]);
                    m.signs.push(Sign {
                        port: from,
                        words: vec![self.result_word(i)],
                    });
                    self.body.moments.push(m);
                }
                Port::Function(i) if ty.marked_result() => {
                    let (name, path) = &self.body.calls[&i];
                    let word = Word::new(
                        Fact::Event(i),
                        Claim::UnusedResult(name.clone(), ty.clone()),
                        *path,
                    );
                    let mut m = Moment::dots(row, vec![]);
                    m.signs.push(Sign {
                        port: Port::Function(i),
                        words: vec![word],
                    });
                    self.body.moments.push(m);
                }
                _ => {}
            }
            return;
        }
        let (dest, to, site) = self.destination(receiver);
        let word = if let Read {
            mode: Mode::Field(field),
            ..
        } = &self.h.events[id].action
        {
            Word::new(
                Fact::Event(id),
                Claim::FieldBorrow {
                    field: field.name.clone(),
                    as_slice: self.h.shared.slices.contains(&id),
                },
                token,
            )
            .also(field.token)
        } else if matches!(from, Port::Function(_)) && ty.is_reference() {
            self.result_word(id)
        } else {
            let claim = match from {
                Port::Column(s) => {
                    let name = self.body.columns[s].label.clone();
                    let to = match dest {
                        Port::Function(call)
                            if self.unused.get(&call) == Some(&Fact::Event(id)) =>
                        {
                            To::DiscardingCall(self.body.calls[&call].0.clone())
                        }
                        _ => to,
                    };
                    if moved {
                        Claim::Move(name, to)
                    } else if self.h.shared.slices.contains(&id) {
                        Claim::SliceRead(name, to)
                    } else {
                        Claim::Copy(name, to)
                    }
                }
                Port::Function(i) if ty.marked_result() => {
                    Claim::Result(self.body.calls[&i].0.clone(), ty.clone(), to)
                }
                Port::Function(_) => match to {
                    To::Caller => Claim::Return(ty.clone()),
                    To::Named(name) | To::DiscardingCall(name) => Claim::Assigned(name, ty.clone()),
                },
                _ => unreachable!("only reads and calls supply a pending result"),
            };
            let mut word = Word::new(Fact::Event(id), claim, token);
            if let Some(site) = site {
                word = word.also(site);
            }
            word
        };
        if let (Port::Function(_), Port::Function(_)) = (from, dest) {
            if ty.marked_result() || ty.is_reference() {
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
                    self.access(s, (id, None))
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
        let mut closes = h.departures().peekable();
        let mut constants = construction::constants(h).into_iter().peekable();
        let mut ends = h.shared.ends.iter().enumerate().peekable();
        for id in 0..=h.events.len() {
            while let Some((release, end)) = ends.next_if(|(_, end)| end.after < id) {
                self.release(lines, release, end);
            }
            while let Some(end) = closes.next_if(|end| end.cut == id) {
                while let Some((_, _, build, field)) =
                    constants.next_if(|&(cut, pos, _, _)| (cut, pos) < (id, end.block.end))
                {
                    self.contribute(build, field);
                }
                let mut dots = vec![];
                for &slot in &end.slots {
                    let reason = match h.exit[slot] {
                        State::Moved(k) => Exit::Moved(lines.number(h.events[k].row)),
                        _ if dropped[slot].is_some() => Exit::Dropped,
                        _ => Exit::Plain,
                    };
                    let claim = Claim::Leaves(
                        f.bindings[slot].label.clone(),
                        f.bindings[slot].ty.clone(),
                        reason,
                    );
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
            while let Some((_, _, build, field)) = constants.next_if(|&(cut, _, _, _)| cut == id) {
                self.contribute(build, field);
            }
            let Some(e) = h.events.get(id) else { break };
            if let Destination::Field(build, field) = self.to[id] {
                self.contribute(build, field);
                continue;
            }
            let row = e.row;
            let fact = Fact::Event(id);
            let dot = match &e.action {
                Enter { slot } => {
                    let var = &f.bindings[*slot];
                    let word = Word::new(
                        fact,
                        Claim::Parameter(var.label.clone(), var.ty.clone()),
                        var.token,
                    );
                    let dot = self.named(*slot, word.clone(), held(f, *slot));
                    self.transfer(
                        row,
                        Port::Caller,
                        Port::Column(*slot),
                        var.ty.moves(),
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
                Inspect { .. } | Complete { .. } => continue,
                Borrow { source, .. } => {
                    if let Destination::Argument(call) = self.to[id] {
                        let word = self.sent(lines, id, *source, call);
                        let dot = self.named(
                            source.slot,
                            word.clone(),
                            self.access(source.slot, (id, None)),
                        );
                        self.transfer(
                            row,
                            Port::Column(source.slot),
                            Port::Function(call),
                            false,
                            word,
                            vec![dot],
                        );
                        continue;
                    }
                    let Destination::Store(write, p) = self.to[id] else {
                        unreachable!("borrow without a destination")
                    };
                    let claim = Claim::Borrow {
                        slice: h.shared.slices.contains(&id),
                        name: f.bindings[p.slot].label.clone(),
                        owner: f.bindings[source.slot].label.clone(),
                    };
                    let word = Word::new(fact, claim, source.token).also(p.token);
                    let dots = vec![
                        self.named(source.slot, word.clone(), Brush::Double),
                        self.receipt(write, p, word.clone()),
                    ];
                    self.transfer(
                        row,
                        Port::Column(source.slot),
                        Port::Column(p.slot),
                        false,
                        word,
                        dots,
                    );
                    continue;
                }
                Read { source, .. } => {
                    self.supply(
                        id,
                        Port::Column(source.slot),
                        source.token,
                        &f.bindings[source.slot].ty,
                    );
                    continue;
                }
                Call { path, result, .. } => {
                    self.supply(id, Port::Function(id), *path, result);
                    continue;
                }
                Build { .. } => {
                    self.finish_build(id);
                    continue;
                }
                Write {
                    target,
                    input: Input::Constant | Input::Computed(_),
                } => {
                    let var = &f.bindings[target.slot];
                    let word = Word::new(
                        fact,
                        Claim::Assigned(var.label.clone(), var.ty.clone()),
                        target.token,
                    );
                    self.receipt(id, *target, word)
                }
                Unused { .. } => {
                    discarded
                        .next()
                        .expect("each unused whole ends at a statement");
                    continue;
                }
                Drop {
                    value,
                    cause: Cause::Discard,
                } => {
                    let Destination::Temporary(slot) = self.to[*value] else {
                        unreachable!("discard has a column")
                    };
                    let end = Claim::TemporaryEnd(
                        h.supplied(f, *value).unwrap().clone(),
                        slot - f.bindings.len() + 1,
                    );
                    let token = discarded
                        .next()
                        .expect("each discarded value ends at a statement");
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
                    let word = Word::new(fact, Claim::Return(f.result.clone()), site);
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
