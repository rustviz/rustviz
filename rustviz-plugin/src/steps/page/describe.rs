//! Give each transfer its destination and each drop its own place on
//! a dot. This pass has no coordinates or compiler queries.
mod construction;

use super::{model::*, *};
use crate::steps::words::{
    temporary, BorrowKind, Change, Claim, Exit, Hidden, Referent, Restriction, To,
};
use crate::steps::written::{Form, Place};
use history::{Action::*, Cause, End, Holder, Input, Loss, Mode, Origin, State};

pub(super) fn path(file: &File, site: Site) -> String {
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

// A reference keeps the same supplier. Its column can nevertheless
// become unusable at a dot on a different column, even within a row.
fn invalidated(h: &History, slot: Slot) -> Option<Fact> {
    let reference = h.shared.references.values().find(|r| r.slot == slot)?;
    Some(match reference.lost? {
        Loss::Close(owner) => Fact::End(owner),
        Loss::Move(id) | Loss::Borrow(id) | Loss::Replace(id) => Fact::Event(id),
        Loss::Activation(call) => {
            let Origin::Issue(issue) = reference.origin else {
                unreachable!()
            };
            let owner = h.shared.loans[&issue].owner;
            let release=h.shared.ends.iter().position(|e|
                h.shared.loans[&e.issue].owner==owner &&
                e.last().is_some_and(|u|matches!(u.by, Holder::Argument{call: c,..} if c==call)) &&
                matches!(h.events[e.issue].action,Borrow{access,..} if access.kind==BorrowKind::Reserved)
            ).expect("a reservation has one end");
            Fact::Release(release)
        }
    })
}

fn argument(h: &History, operand: Id) -> Site {
    match h.events[operand].action {
        Read { source, .. } | Borrow { source, .. } => source.token,
        _ => unreachable!("saved reference operand"),
    }
}

fn last_use(f: &Function, h: &History, end: Id) -> Site {
    match h.events[end].action {
        Read { source, .. } | Mention { source, .. } => source.token,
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
    // Follow each demanding name back to the borrow that supplied it.
    // A saved argument can itself be a copy. Several trails can share
    // a prefix, so visit each receipt only once, in history order.
    fn suppliers(&self, demands: &[history::Demand], links: &mut Vec<Site>) {
        let events = &self.h.events;
        let mut names = std::collections::BTreeSet::new();
        for d in demands {
            let mut receipt = match d.by {
                Holder::Named { receipt, .. } => receipt,
                Holder::Argument { operand, .. } if operand == d.issue => continue,
                Holder::Argument { operand, .. } => match events[operand].action {
                    Read { receipt, .. } | Borrow { receipt, .. } => receipt,
                    _ => unreachable!("reference argument"),
                },
            };
            while names.insert(receipt) {
                let Write {
                    input: Input::From(i),
                    ..
                } = events[receipt].action
                else {
                    unreachable!("receipt of a local borrow")
                };
                if i == d.issue {
                    break;
                }
                let Read { receipt: prior, .. } = events[i].action else {
                    unreachable!("copy of a shared reference")
                };
                receipt = prior;
            }
        }
        for id in names {
            let Write {
                target,
                input: Input::From(i),
            } = events[id].action
            else {
                unreachable!()
            };
            links.extend([argument(self.h, i), self.f.bindings[target.slot].token]);
        }
    }

    // A reservation can start while an older named reference
    // still keeps this owner borrowed. Find its last use during the
    // arguments. A reference introduced later does not qualify.
    fn readers(&self, start: Id, call: Id, owner: Slot) -> (Vec<String>, Vec<Site>) {
        let h = self.h;
        let mut current = BTreeMap::new();
        for event in &h.events[start + 1..call] {
            let (source, receipt) = match event.action {
                Read {
                    source, receipt, ..
                }
                | Borrow {
                    source, receipt, ..
                } if receipt < start => (source, receipt),
                _ => continue,
            };
            let Some(reference) = h.shared.references.get(&receipt) else {
                continue;
            };
            let Origin::Issue(issue) = reference.origin else {
                continue;
            };
            if h.shared.loans[&issue].owner == owner {
                let by = Holder::Named {
                    slot: source.slot,
                    receipt,
                };
                current.insert(source.slot, (history::Demand { issue, by }, source.token));
            }
        }
        let mut names = vec![];
        let mut links = vec![];
        let mut demands = vec![];
        for (slot, (demand, site)) in current {
            names.push(self.f.bindings[slot].label.clone());
            links.push(site);
            let end = &h.shared.ends[self.until[&demand.issue]];
            links.push(last_use(
                self.f,
                h,
                end.last().expect("no choice within a reservation").after,
            ));
            demands.push(demand);
        }
        self.suppliers(&demands, &mut links);
        (names, links)
    }

    fn explanation(&self, gap_id: usize, slot: Slot, answer: &history::Answer) -> Word {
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
            let Origin::Issue(k) = h.shared.references[&receipt].origin else {
                unreachable!("loss without a local issue")
            };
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
                    // Identify the assignment by its left-hand token.
                    // The action itself can happen several rows later.
                    (Change::Assignment, target.token.first, target.token)
                }
                Loss::Close(_) => (Change::End, owner.scope.last, last_byte(owner.scope)),
                Loss::Borrow(i) => (Change::Borrow, h.events[i].row, argument(h, i)),
                Loss::Activation(i) => (Change::Borrow, h.events[i - 1].row, body.calls[&i].1),
            };
            let Borrow { source, .. } = h.events[k].action else {
                unreachable!()
            };
            links.extend([owner.token, source.token, site]);
            Claim::Invalid {
                name,
                owner: owner.label.clone(),
                cause,
                line: row,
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
            for d in &answer.demands {
                last = last.max(self.until[&d.issue]);
                let Borrow { access, .. } = h.events[d.issue].action else {
                    unreachable!()
                };
                restriction.through = access.through;
                let label = match d.by {
                    Holder::Named { slot: s, .. } => {
                        links.push(f.bindings[s].token);
                        f.bindings[s].label.clone()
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
            let end = &h.shared.ends[last];
            if hidden.is_none() {
                links.push(match end.point {
                    End::Use(u) => last_use(f, h, u.after),
                    End::Entry { turn, .. } => {
                        let t = &h.turns[turn];
                        branch::entrance(self.file, &t.fork, t.arm).1
                    }
                });
            }
            self.suppliers(&answer.demands, &mut links);
            Claim::Borrowed {
                restriction,
                owner: name,
                holders,
                several: answer
                    .demands
                    .iter()
                    .any(|d| d.issue != answer.demands[0].issue),
                until: vec![end.row(h)],
                hidden,
            }
        } else if let Some((spelling, by)) = hidden {
            let value = match answer.state {
                State::Full(_) => Hidden::Full,
                State::Empty => Hidden::Empty,
                State::Moved(id) => Hidden::Moved(h.events[id].row),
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
                            Referent::Local(owner.label.clone())
                        }
                        Origin::Parameter(s) => {
                            links.push(f.bindings[s].token);
                            let (Kind::Shared(kind) | Kind::Mutable(kind)) = &var.ty else {
                                unreachable!()
                            };
                            Referent::External(kind.clone())
                        }
                        Origin::Literal => Referent::Literal,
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
                    line: h.events[id].row,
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
    ChosenArgument(Id),
    Field(Id, usize),
    Calculation,
    Caller,
    Temporary(Slot),
    Saving(branch::ResultSlot),
    Testing(branch::TestSlot),
    Unused,
}

struct Book<'a> {
    file: &'a File,
    f: &'a Function,
    h: &'a History,
    body: Body,
    to: Vec<Destination>,
    plan: &'a branch::Plan,
    builds: BTreeMap<Id, construction::Mount>,
    until: BTreeMap<Id, Id>,
}

// A mark can lie above or below the row where its change happens.
// An assignment is dated by its operand but happens at the end of
// its statement. A loan ending there waits for it too. A macro
// borrows a name where it's written, but has its dot on the last
// row. A parameter belongs to the body, so nothing above the row of
// its brace settles it. The borrow checker skips code after a final return.
fn unsettled(f: &Function, h: &History) -> Vec<Vec<(usize, usize)>> {
    let mut rows = vec![vec![]; f.bindings.len()];
    if let Some(end) = f.body.return_end() {
        rows.fill(vec![(end, f.body.block.last)]);
    }
    let finish = |token: Site| {
        h.closes
            .iter()
            .flat_map(|c| &c.statements)
            .filter(|s| s.start <= token.start && token.end <= s.end)
            .min_by_key(|s| s.end - s.start)
            .expect("an assignment is in a statement")
            .last
    };
    let mut full = vec![false; f.bindings.len()];
    for e in &h.events {
        match e.action {
            Enter { slot } => {
                full[slot] = true;
                rows[slot].push((e.row, f.body.block.first));
            }
            Read {
                source,
                mode: Mode::Move,
                ..
            } => full[source.slot] = false,
            Borrow { source, .. } if f.bindings[source.slot].mutable => {
                rows[source.slot].push((source.token.first, e.row));
            }
            // The old value can still be used in the operand, so
            // replacing it doesn't change the line.
            Write { target, .. } if !std::mem::replace(&mut full[target.slot], true) => {
                rows[target.slot].push((e.row, finish(target.token)));
            }
            _ => {}
        }
    }
    for end in &h.shared.ends {
        let owner = h.shared.loans[&end.issue].owner;
        let Some(last) = end.last() else { continue };
        let token = match h.events[last.after].action {
            Inspect { slot, .. } => f.bindings[slot].token,
            Write { target, .. } => target.token,
            _ => continue,
        };
        if f.bindings[owner].mutable {
            rows[owner].push((h.events[last.after].row, finish(token)));
        }
    }
    for r in h.shared.references.values() {
        if let Some(Loss::Replace(k)) = r.lost {
            let write = h.events[k..].iter().find_map(|e| match e.action {
                Write { target, .. } => Some((e.row, finish(target.token))),
                _ => None,
            });
            rows[r.slot].push(write.expect("a replacement has a write"));
        }
    }
    rows
}

pub(super) fn body(
    file: &File,
    owner: u32,
    heading: Site,
    f: &Function,
    h: &History,
    plan: &branch::Plan,
) -> Body {
    let mut b = Body {
        owner,
        top: heading.first,
        bottom: f.body.block.last,
        columns: vec![],
        omitted: Default::default(),
        tokens: vec![],
        calls: BTreeMap::new(),
        intervals: (0..f.bindings.len()).map(|_| vec![]).collect(),
        moments: vec![],
        branches: None,
    };
    let mut unsettled = unsettled(f, h);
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
        let scope = (slot >= f.parameters && var.declared.first < var.declared.last).then(|| {
            let word = Word::new(
                Fact::Scope(slot),
                Claim::Scope(label.clone(), var.declared.last),
                var.token,
            )
            .also(last_byte(var.declared));
            (var.declared, word)
        });
        b.columns.push(Column {
            label,
            heading,
            scope,
            invalid: invalidated(h, slot),
            hidden: vec![],
            unsettled: std::mem::take(&mut unsettled[slot]),
        });
        b.tokens.push((var.token, Port::Column(slot)));
    }

    for result in &plan.columns {
        b.columns.push(Column {
            label: result.label.clone(),
            heading: vec![result.heading.clone()],
            scope: None,
            unsettled: vec![],
            invalid: None,
            hidden: vec![],
        });
        b.intervals.push(vec![]);
    }
    // A consumer occurs after the operation that supplies it, sometimes
    // many steps after. Record the relation once, then walk in producer order.
    let mut to = vec![Destination::Unused; h.events.len()];
    for t in &h.turns {
        if let (Input::From(k), Some(&place)) = (&t.input, plan.tested.get(&t.fork.extent.start)) {
            to[*k] = Destination::Testing(place);
        }
    }
    let mut dropped = vec![None; f.bindings.len()];
    for (id, e) in h.events.iter().enumerate() {
        match &e.action {
            // The implicit copy shares its single token with the write.
            Read {
                mode: Mode::Update, ..
            } => {}
            Read { source, .. } | Borrow { source, .. } | Mention { source, .. } => {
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
                if !capture {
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
                b.calls.insert(id, (path(file, *site), *site));
                b.tokens.push((*site, Port::Function(id)));
                for arg in args {
                    if let Input::From(i) = arg {
                        to[*i] = Destination::Argument(id);
                        if let Save {
                            input: Input::From(k),
                            ..
                        } = h.events[*i].action
                        {
                            to[k] = Destination::ChosenArgument(id);
                        }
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
            Save {
                choice,
                input: Input::From(i),
                ..
            } => {
                if let Some(&place) = plan.places.get(&choice.start) {
                    to[*i] = Destination::Saving(place);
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
                    scope: None,
                    invalid: None,
                    hidden: vec![],
                    // No program can name it.
                    unsettled: vec![(0, usize::MAX)],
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
        .enumerate()
        .map(|(k, end)| (end.issue, k))
        .collect();
    let mut book = Book {
        file,
        f,
        h,
        body: b,
        plan,
        builds: construction::mounts(f, h, &to),
        to,
        until,
    };
    for (i, gap) in h.gaps.iter().enumerate() {
        for (&slot, answer) in gap.active.iter().zip(&gap.slots) {
            let word = book.explanation(i, slot, answer);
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
    book.events(&dropped);
    book.group_results();
    book.body
}

impl Book<'_> {
    fn named(&self, slot: Slot, word: Word, after: Brush) -> Dot {
        Dot {
            slot,
            install: None,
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
            Destination::Saving(r) => (
                Port::Column(r.slot),
                To::Named(format!("the result of the {} expression", r.keyword)),
                Some(r.token),
            ),
            Destination::Argument(i) | Destination::ChosenArgument(i) => {
                let (name, site) = &self.body.calls[&i];
                (Port::Function(i), To::Named(name.clone()), Some(*site))
            }
            Destination::Caller => (Port::Caller, To::Caller, None),
            Destination::Testing(_)
            | Destination::Unused
            | Destination::Calculation
            | Destination::Field(..) => {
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
        dot.install = Some(write);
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
                    // The same callee can have one sign per arm. Give the
                    // sign the support and links of this very transfer.
                    Port::Function(id) => match word.fact {
                        Fact::Event(k) if matches!(self.to[k], Destination::ChosenArgument(i) if i==id) => word.clone(),
                        Fact::Event(k) if k==id && matches!(self.to[k],Destination::Testing(_))=>word.clone(),
                        _ => {
                            let (name, site) = &self.body.calls[&id];
                            Word::new(Fact::Function(id), Claim::Function(name.clone()), *site)
                        }
                    },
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
            if m.construction()
                || m.signs
                    .iter()
                    .any(|s| matches!(s.words[0].claim, Claim::SuppliesArgument { .. }))
            {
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
        let point = at.1.map_or((at.0, usize::MAX), |r| {
            self.h.shared.ends[r].at(&self.h.turns)
        });
        let mut brush = held(self.f, s);
        for (id, end) in self.h.shared.ends.iter().enumerate() {
            if self.h.shared.loans[&end.issue].owner == s
                && (end.issue, usize::MAX) <= point
                && (point, at.1) < (end.at(&self.h.turns), Some(id))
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
        let Some(end) = end.last() else { return false };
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
            !matches!(fact, Some(Fact::Release(i)) if self.h.shared.ends[i].last().is_some_and(|u|u.after==end.after))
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

    fn release(&mut self, id: Id, end: &history::LoanEnd) {
        let issue = end.issue;
        let owner = self.h.shared.loans[&issue].owner;
        let point = end.at(&self.h.turns);
        let after = self.access(owner, (point.0, Some(id)));
        let direct = end
            .last()
            .is_some_and(|u| matches!(u.by, Holder::Argument { operand, .. } if operand == issue));
        // Test the state after the whole operation. Two arrows on
        // separate tracks can end at the very same return.
        let still = self.h.shared.ends.iter().any(|other| {
            (other.issue, usize::MAX) <= point
                && point < other.at(&self.h.turns)
                && self.h.shared.loans[&other.issue].owner == owner
        });
        if direct && self.join_return(id, end, owner, after, still) {
            return;
        }
        let label = self.body.columns[owner].label.clone();
        let Borrow { source, access, .. } = self.h.events[issue].action else {
            unreachable!()
        };
        if let End::Entry { turn, departed } = &end.point {
            let t = &self.h.turns[*turn];
            let token = branch::entrance(self.file, &t.fork, t.arm).1;
            // One arrow for the issue, even when several names
            // carry it at the split. Start at the first in source order.
            let keeper = &departed[0];
            let names = departed
                .iter()
                .map(|r| self.f.bindings[r.slot].label.clone())
                .collect();
            let claim = Claim::Away {
                names,
                owner: label,
                still,
            };
            let mut word = Word::new(Fact::Release(id), claim, token).also(source.token);
            for r in departed {
                word = word.also(self.f.bindings[r.slot].token);
                for &site in &r.uses {
                    word = word.also(site);
                }
            }
            let dots = vec![
                self.named(owner, word.clone(), after),
                self.named(keeper.slot, word.clone(), held(self.f, keeper.slot)),
            ];
            self.transfer(
                end.row(self.h),
                Port::Column(keeper.slot),
                Port::Column(owner),
                false,
                word,
                dots,
            );
            return;
        }
        let end = end.last().unwrap();
        let (from, claim) = match end.by {
            Holder::Named { slot: s, .. } => (
                Port::Column(s),
                Claim::Release {
                    on_way: self
                        .plan
                        .last_read
                        .get(&s)
                        .is_some_and(|&row| row > self.h.events[end.after].row),
                    still,
                    last: self.body.columns[s].label.clone(),
                    line: self.h.events[end.after].row,
                    owner: label,
                },
            ),
            Holder::Argument { call, .. } => (
                Port::Function(call),
                Claim::Returned {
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
                if w.call == call && w.keeps(issue) {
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
        if let Destination::Testing(place) = receiver {
            let call = self.body.calls[&id].0.clone();
            let claim = Claim::Tested {
                call,
                ty: ty.clone(),
                keyword: place.keyword,
            };
            let word = Word::new(Fact::Event(id), claim, token).also(place.anchor);
            if let Some(slot) = place.slot {
                let dot = self.named(slot, word.clone(), Brush::Waiting);
                self.transfer(row, from, Port::Column(slot), moved, word, vec![dot]);
            } else {
                let mut m = Moment::dots(row, vec![]);
                m.signs.push(Sign {
                    port: from,
                    words: vec![word],
                });
                self.body.moments.push(m);
            }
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
        let claim = match from {
            Port::Column(s) => {
                let name = self.body.columns[s].label.clone();
                if moved {
                    Claim::Move(name, to)
                } else {
                    Claim::Copy(name, to)
                }
            }
            Port::Function(i) if ty.marked_result() => {
                Claim::Result(self.body.calls[&i].0.clone(), ty.clone(), to)
            }
            Port::Function(_) if matches!(receiver, Destination::Saving(_)) => {
                Claim::Provides(ty.clone())
            }
            Port::Function(_) => match to {
                To::Caller => Claim::Return(ty.clone()),
                To::Named(name) => Claim::Assigned(name, ty.clone()),
            },
            _ => unreachable!("only reads and calls supply a pending result"),
        };
        let mut word = Word::new(Fact::Event(id), claim, token);
        if let Some(site) = site {
            word = word.also(site);
        }
        if let (Port::Function(_), Port::Function(_)) = (from, dest) {
            if ty.marked_result() {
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
            Destination::Saving(r) => dots.push(self.named(r.slot, word.clone(), Brush::Waiting)),
            _ => {}
        }
        self.transfer(row, from, dest, moved, word, dots);
    }

    fn events(&mut self, dropped: &[Option<Id>]) {
        let f = self.f;
        let h = self.h;
        let mut discarded = f.discards.iter().map(|&s| last_byte(s));
        let mut closes = h.departures().peekable();
        let mut constants = construction::constants(h).into_iter().peekable();
        let mut ends = h.shared.ends.iter().enumerate().peekable();
        for id in 0..=h.events.len() {
            while let Some((release, end)) =
                ends.next_if(|(_, end)| end.at(&h.turns) < (id, usize::MAX))
            {
                self.release(release, end);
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
                        State::Moved(k) => Exit::Moved(h.events[k].row),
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
                        install: None,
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
                Mention {
                    source,
                    pattern,
                    receipt,
                } => {
                    let s = source.slot;
                    let var = &f.bindings[s];
                    let claim = Claim::Mention {
                        name: var.label.clone(),
                        reference: var.ty.is_reference(),
                    };
                    let word = Word::new(fact, claim, source.token).also(*pattern);
                    let after = if receipt.is_some() {
                        self.access(s, (id, None))
                    } else {
                        Brush::Missing
                    };
                    self.named(s, word, after)
                }
                Inspect { .. } | Complete { .. } => continue,
                Borrow { source, access, .. } => {
                    if let Destination::Argument(call) = self.to[id] {
                        let (name, path) = &self.body.calls[&call];
                        let (readers, links) =
                            if access.kind == BorrowKind::Reserved && !access.through {
                                self.readers(id, call, source.slot)
                            } else {
                                (vec![], vec![])
                            };
                        let claim = Claim::CallBorrow {
                            access: *access,
                            readers,
                            joined: false,
                            still: false,
                            call: name.clone(),
                            owner: f.bindings[source.slot].label.clone(),
                        };
                        let mut word = Word::new(fact, claim, source.token).also(*path);
                        for site in links {
                            word = word.also(site);
                        }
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
                Save { input, result, .. } if matches!(self.to[id], Destination::Argument(_)) => {
                    // A name already has an arrow to the call. A whole
                    // forwarded result already has its own sign. Keep
                    // scalar supplies visible at the same boundary.
                    if let Input::From(k) = *input {
                        if matches!(h.events[k].action, Read { .. }) || result.marked_result() {
                            continue;
                        }
                    }
                    let Destination::Argument(call) = self.to[id] else {
                        unreachable!()
                    };
                    let (name, path) = &self.body.calls[&call];
                    let word = Word::new(
                        fact,
                        Claim::SuppliesArgument {
                            call: name.clone(),
                            ty: result.clone(),
                        },
                        e.arm_value.expect("argument in selected arm"),
                    )
                    .also(*path);
                    let mut m = Moment::dots(row, vec![]);
                    m.signs.push(Sign {
                        port: Port::Function(call),
                        words: vec![word],
                    });
                    self.body.moments.push(m);
                    continue;
                }
                Save {
                    choice,
                    input: Input::Constant | Input::Computed(_),
                    result,
                } => {
                    let branch::ResultSlot { slot, token, .. } = self.plan.places[&choice.start];
                    let origin = e.arm_value.expect("selected supplier");
                    let word = Word::new(fact, Claim::Provides(result.clone()), origin).also(token);
                    self.named(slot, word, Brush::Waiting)
                }
                Write {
                    target,
                    input: Input::From(k),
                } => {
                    let Save {
                        choice, ref result, ..
                    } = h.events[*k].action
                    else {
                        continue;
                    };
                    let r = self.plan.places[&choice.start];
                    let s = r.slot;
                    let moved = result.moves();
                    let word = Word::new(
                        fact,
                        Claim::Install {
                            name: f.bindings[target.slot].label.clone(),
                            keyword: r.keyword,
                            moved,
                        },
                        target.token,
                    )
                    .also(r.token);
                    let enter = self.receipt(id, *target, word.clone());
                    if s == target.slot {
                        self.body.moments.push(Moment::dots(row, vec![enter]));
                        continue;
                    }
                    let leave = Dot {
                        slot: s,
                        install: None,
                        words: vec![word.clone()],
                        drop: None,
                        after: None,
                    };
                    self.transfer(
                        row,
                        Port::Column(s),
                        Port::Column(target.slot),
                        moved,
                        word,
                        vec![leave, enter],
                    );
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
                        e.arm_value.unwrap_or(target.token),
                    )
                    .also(target.token);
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
                    cause: Cause::Test { turn, completed },
                } => {
                    let t = &h.turns[*turn];
                    let p = self.plan.tested[&t.fork.extent.start];
                    let (call, path) = &self.body.calls[value];
                    let arm =
                        matches!(t.fork.arms[0].label, history::Label::Let { .. }).then_some(t.arm);
                    let mut word = Word::new(
                        Fact::TestEnd(path.start, arm),
                        Claim::TestEnd(call.clone()),
                        *path,
                    )
                    .also(last_byte(*completed));
                    if arm == Some(1) {
                        word = word.also(branch::entrance(self.file, &t.fork, 1).1);
                    }
                    Dot {
                        slot: p.slot.expect("tested value with a drop"),
                        install: None,
                        words: vec![word],
                        drop: Some(id),
                        after: None,
                    }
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
                        install: None,
                        words: vec![Word::new(fact, end, token)],
                        drop: Some(id),
                        after: None,
                    }
                }
                Return {
                    input: Input::Constant | Input::Computed(_),
                } => {
                    let site = e.arm_value.unwrap_or_else(|| {
                        let result = f.body.result().expect("explicit result");
                        match result.form {
                            Form::Literal(site) => site,
                            Form::Calculate { .. } => result.site,
                            _ => unreachable!("value without a named source"),
                        }
                    });
                    let word = Word::new(fact, Claim::Return(f.result.clone()), site);
                    self.transfer(row, Port::Literal, Port::Caller, false, word, vec![]);
                    continue;
                }
                // The supplying transfer, replacement dot or closing
                // dot already accounts for these instructions.
                Compute { .. } | Save { .. } | Return { .. } | Drop { .. } => continue,
            };
            self.body.moments.push(Moment::dots(row, vec![dot]));
        }
    }
}
