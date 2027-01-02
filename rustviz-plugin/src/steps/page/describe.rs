//! Give each transfer its destination and each drop its own place on
//! a dot. This pass has no coordinates or compiler queries.
pub(super) mod construction;
mod elements;
mod indirect;
mod lifetime;
pub(super) mod loss;
mod results;

use super::{model::*, *};
use crate::steps::words::{
    temporary, BorrowKind, Change, Claim, Exit, Hidden, Line, Pointee, ReadFor, Readers, Referent,
    Remaining, Restriction, To, WriteFrom,
};
use crate::steps::written::{Form, Place};
use history::{Action::*, Cause, End, Holder, Input, Mode, Origin, SliceRange, State};

// A loan can keep an earlier loan alive without pointing to
// the same place. Stop at the first call on the receipt chain.
pub(super) fn supplier(h: &History, mut origin: Origin) -> Origin {
    let shared = &h.shared;
    while let Origin::Issue(k) = origin {
        let loan = &shared.loans[&k];
        if loan.parent.is_none() {
            break;
        }
        origin = shared.references[&loan.receipt].origin;
    }
    origin
}

pub(super) fn result_owners(f: &Function, h: &History, call: Id) -> Vec<String> {
    let mut owners = vec![];
    for k in &h.shared.results[&call] {
        let owner = h.shared.loans[k].owner;
        let label = &f.bindings[owner].label;
        if !owners.contains(label) {
            owners.push(label.clone());
        }
    }
    owners
}

pub(super) fn path(file: &File, site: Site, f: &Function) -> String {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let text = file.snippet(site);
    if text.starts_with('[') && text.ends_with(']') {
        return "Index::index".into();
    }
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

pub(super) fn referent(b: &crate::steps::written::Binding) -> Referent {
    match &b.ty {
        Kind::Mutable(t) | Kind::Shared(t) => Referent::External(t.clone(), b.label.clone()),
        Kind::Value(_) => Referent::Local(b.label.clone()),
    }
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

fn argument(h: &History, operand: Id) -> Site {
    match h.events[operand].action {
        Read { source, .. } | Borrow { source, .. } | Load { source, .. } => source.token,
        Lend { site, .. } => site,
        Call { path, .. } => path,
        Build { ref shape, .. } => shape.head,
        Save {
            input: Input::From(k),
            ..
        } => argument(h, k),
        _ => unreachable!("saved reference operand"),
    }
}

fn last_use(f: &Function, h: &History, end: Id) -> Site {
    match h.events[end].action {
        Read { source, .. } | Mention { source, .. } | Load { source, .. } => source.token,
        Write { target, .. } | Store { target, .. } | DropThrough { target, .. } => target.token,
        Inspect { slot, .. } => f.bindings[slot].token,
        InspectResult { call } => {
            let Call { path, .. } = h.events[call].action else {
                unreachable!()
            };
            path
        }
        Retire { slot } => last_byte(f.bindings[slot].scope),
        Compute {
            operator: history::Operator::CopyElement,
            ref args,
            ..
        } => {
            let [Input::From(call)] = args[..] else {
                unreachable!()
            };
            let Call { path, .. } = h.events[call].action else {
                unreachable!()
            };
            path
        }
        Complete { call } => {
            let Call { path, .. } = h.events[call].action else {
                unreachable!()
            };
            path
        }
        Borrow { source, .. } => source.token,
        Build { ref shape, .. } => shape.head,
        _ => unreachable!("last demand for a local reference"),
    }
}

impl Book<'_> {
    // Follow the names of each shared loan back through the copies.
    // A saved argument can itself be a copy. Several trails can share
    // a prefix, so visit each receipt only once, in history order.
    fn suppliers(&self, demands: &[history::Demand], links: &mut Vec<Site>) {
        let events = &self.h.events;
        let mut names = std::collections::BTreeSet::new();
        for d in demands {
            if !matches!(events[d.issue].action, Borrow { access, .. } if access.kind == BorrowKind::Shared)
            {
                continue;
            }
            if self
                .h
                .shared
                .enclosed
                .values()
                .any(|v| v.by == d.by && v.issues.contains(&d.issue))
            {
                continue;
            }
            let mut receipt = match d.by {
                Holder::Contribution { .. } => unreachable!("missing saved input"),
                Holder::Lifetime { .. } | Holder::Parameter { .. } => continue,
                Holder::Storage { .. }
                | Holder::Tested { .. }
                | Holder::Element { .. }
                | Holder::Replaced { .. } => {
                    unreachable!("storage cannot carry a demand")
                }
                Holder::Named { receipt, .. } => receipt,
                Holder::Argument { operand, .. } if operand == d.issue => continue,
                Holder::Argument { operand, .. } => match events[operand].action {
                    Read { receipt, .. } | Borrow { receipt, .. } => receipt,
                    Call { .. } => continue,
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
                if i == d.issue || matches!(events[i].action, Call { .. }) {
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

    // The history supplies the holders, including copies of one
    // loan. Link to their uses during argument evaluation, to the
    // actual loan ends, and back along the supplying writes.
    fn readers(&self, id: Id, call: Id, links: &mut Vec<Site>) -> Option<Readers> {
        let h = self.h;
        let earlier = h.shared.at_reservation.get(&id)?;
        let mut reads = BTreeMap::new();
        for e in &h.events[id + 1..call] {
            if let Read {
                source, receipt, ..
            }
            | Load {
                source, receipt, ..
            }
            | Borrow {
                source, receipt, ..
            } = e.action
            {
                reads.insert(receipt, source.token);
            }
        }
        let mut demands = vec![];
        let mut holders = vec![];
        let mut distinct = std::collections::BTreeSet::new();
        let mut lifetime = false;
        let mut carried = false;
        let mut seen = std::collections::BTreeSet::new();
        for &d in earlier {
            let issue = d.issue;
            let receipt = match d.by {
                Holder::Named { receipt, .. } => receipt,
                Holder::Lifetime {
                    receipt: Some(r),
                    argument: None,
                    ..
                } => {
                    lifetime = true;
                    links.push(argument(h, issue));
                    r
                }
                _ => unreachable!("unnamed demand at reservation"),
            };
            let slot = h.shared.holder_slot(receipt);
            if h.shared
                .enclosed
                .get(&receipt)
                .is_some_and(|v| v.issues.contains(&issue))
            {
                carried = true;
                links.push(self.f.bindings[slot].token);
            }
            let end = &h.shared.ends[self.until[&issue]];
            let last = match &end.point {
                End::Use(u) => last_use(self.f, h, u.after),
                End::Entry { turn, .. } => {
                    let t = &h.turns[*turn];
                    branch::entrance(self.file, &t.fork, t.arm).1
                }
            };
            distinct.insert(issue);
            if seen.insert(slot) {
                holders.push(self.f.bindings[slot].label.clone());
            }
            // A use on another continuation can keep this
            // receipt live even on a skip with no such read.
            links.extend(reads.get(&receipt).copied());
            links.push(last);
            demands.push(d);
        }
        self.suppliers(&demands, links);
        Some(Readers::Present {
            holders,
            lifetime,
            carried,
            loans: distinct.len(),
        })
    }

    fn explanation(&self, gap_id: usize, slot: Slot, answer: &history::Answer) -> Word {
        let (f, h, body) = (self.f, self.h, &self.body);
        let var = &f.bindings[slot];
        let waiting_for = |call: Id| {
            let (name, path) = &body.calls[&call];
            if self.file.snippet(*path).starts_with('[') {
                format!("the brackets on L{}", path.first)
            } else {
                name.clone()
            }
        };
        let name = var.label.clone();
        let mut links = vec![];
        let hidden = answer.hidden_by.map(|by| {
            let selected = &f.bindings[by];
            links.push(selected.token);
            (var.spelling.clone(), selected.label.clone())
        });
        let line = if answer.invalid.is_some() {
            let State::Full(receipt) = answer.state else {
                unreachable!()
            };
            let loss = &self.losses[&receipt];
            let owner = &f.bindings[loss.source.slot];
            let blocked = h.shared.blocked.get(&receipt);
            let via = if blocked.is_some() {
                None
            } else {
                let reference = &h.shared.references[&receipt];
                // The operation that blocks this use can name an
                // intermediate pointer. Only a conflict on a required
                // input needs the call's signature to explain the loss.
                let k = reference.obstacle().expect("lost public loan");
                let origin = supplier(self.h, reference.origin);
                match origin {
                    Origin::Result(id) if h.shared.results[&id].contains(&k) => {
                        let call = self.via(origin, &mut links).expect("result supplier");
                        for &other in &h.shared.results[&id] {
                            if other != k {
                                links.push(argument(h, other));
                            }
                        }
                        Some(crate::steps::words::WouldKeep {
                            signature: (!self
                                .file
                                .snippet(self.body.calls[&id].1)
                                .starts_with('['))
                            .then_some(call),
                            owners: result_owners(self.f, self.h, id),
                        })
                    }
                    _ => None,
                }
            };
            links.extend([owner.token, loss.source.token, loss.site]);
            Line::Invalid {
                carried: blocked.is_some(),
                via,
                through: loss.through,
                name,
                owner: owner.label.clone(),
                cause: loss.cause.clone(),
                line: loss.line,
                hidden,
            }
        } else if !answer.demands.is_empty() {
            let mut holders = Vec::new();
            let mut restriction = Restriction::default();
            let mut calls = std::collections::BTreeSet::new();
            let mut named = std::collections::BTreeSet::new();
            for d in &answer.demands {
                let Borrow { access, .. } = h.events[d.issue].action else {
                    unreachable!()
                };
                restriction.through = access.through;
                restriction.carried |= h
                    .shared
                    .enclosed
                    .values()
                    .any(|v| v.by == d.by && v.issues.contains(&d.issue));
                let mut label = match d.by {
                    Holder::Storage { .. }
                    | Holder::Tested { .. }
                    | Holder::Element { .. }
                    | Holder::Replaced { .. } => {
                        unreachable!("storage ends are not keepers")
                    }
                    Holder::Parameter { slot: s } => {
                        restriction.lifetime = true;
                        links.extend([argument(h, d.issue), f.bindings[s].token]);
                        if !named.insert(s) {
                            continue;
                        }
                        f.bindings[s].label.clone()
                    }
                    Holder::Lifetime {
                        slot: s,
                        argument: input,
                        ..
                    } => {
                        restriction.lifetime = true;
                        links.push(argument(h, d.issue));
                        if let Some((operand, call)) = input {
                            let (_, path) = &body.calls[&call];
                            links.extend([argument(h, operand), *path]);
                            if !calls.insert(call) {
                                continue;
                            }
                            waiting_for(call)
                        } else {
                            links.push(f.bindings[s].token);
                            if !named.insert(s) {
                                continue;
                            }
                            f.bindings[s].label.clone()
                        }
                    }
                    Holder::Named { slot: s, receipt } => {
                        let gap = &h.gaps[gap_id];
                        let current = gap.active.binary_search(&s).expect("named keeper in scope");
                        restriction.lifetime |= matches!(gap.slots[current].state, State::Moved(_));
                        if access.kind == BorrowKind::Mutable
                            && (!f.bindings[s].ty.is_mutable_reference()
                                || h.shared
                                    .references
                                    .get(&receipt)
                                    .is_none_or(|r| r.origin != Origin::Issue(d.issue)))
                        {
                            restriction.indirect = true;
                        }
                        if !named.insert(s) {
                            continue;
                        }
                        links.push(f.bindings[s].token);
                        let mut name = f.bindings[s].label.clone();
                        if let Some(r) = h.shared.references.get(&receipt) {
                            let origin = r.origin;
                            let origin = if access.through {
                                origin
                            } else {
                                supplier(self.h, origin)
                            };
                            if let Some(call) = self.via(origin, &mut links) {
                                if access.kind == BorrowKind::Mutable && answer.demands.len() == 1 {
                                    restriction.signature = Some(call);
                                } else {
                                    name.push_str(&format!(" (from {call})"));
                                }
                            }
                        }
                        name
                    }
                    Holder::Contribution { operand, build } => {
                        let construction::Mount::Number(n) = self.builds[&build] else {
                            unreachable!()
                        };
                        if access.kind == BorrowKind::Mutable {
                            restriction.indirect = true;
                        }
                        links.extend([argument(h, operand), argument(h, build)]);
                        if !calls.insert(build) {
                            continue;
                        }
                        format!("◇{n}")
                    }
                    Holder::Argument { operand, call } => {
                        if access.kind == BorrowKind::Mutable
                            && (operand != d.issue || h.shared_input(call, operand))
                        {
                            restriction.indirect = true
                        }
                        let (_, site) = &body.calls[&call];
                        links.extend([argument(h, operand), *site]);
                        if !calls.insert(call) {
                            continue;
                        }
                        waiting_for(call)
                    }
                };
                if let Holder::Parameter { slot: s }
                | Holder::Named { slot: s, .. }
                | Holder::Lifetime {
                    slot: s,
                    argument: None,
                    ..
                } = d.by
                {
                    if answer
                        .demands
                        .iter()
                        .any(|x| x.issue == d.issue && x.by == Holder::Parameter { slot: s })
                    {
                        label = format!("the lifetime of {label}");
                    }
                }
                if access.kind == BorrowKind::Shared {
                    holders.push(label);
                } else {
                    restriction
                        .mutable
                        .get_or_insert_with(|| (Vec::new(), access.kind))
                        .0
                        .push(label);
                }
            }
            restriction.elements =
                self.element_loans(&h.gaps[gap_id], slot, &answer.demands, &mut links);
            if let Some(slot) = lifetime::via(h, &answer.demands) {
                restriction.element_lifetime = Some(f.bindings[slot].label.clone());
                links.push(f.bindings[slot].token);
            }
            // A date on a line concerns the borrowed object. A
            // pointer can leave scope before that object's final use.
            let last = answer
                .demands
                .iter()
                .map(|d| &h.shared.ends[self.until[&d.issue]])
                .max_by_key(|e| e.demand(&h.turns))
                .unwrap();
            let (site, date) = match last.requirement() {
                history::Requirement::Use(k) => (last_use(f, h, k), h.events[k].row),
                history::Requirement::Entrance { turn } => {
                    let t = &h.turns[turn];
                    (
                        branch::entrance(self.file, &t.fork, t.arm).1,
                        t.fork.arms[t.arm]
                            .body
                            .map_or(t.fork.test.last, |b| b.first),
                    )
                }
            };
            links.push(site);
            self.suppliers(&answer.demands, &mut links);
            Line::Borrowed {
                restriction,
                owner: name,
                holders,
                several: answer
                    .demands
                    .iter()
                    .any(|d| d.issue != answer.demands[0].issue),
                until: vec![date],
                hidden,
            }
        } else if let Some((spelling, by)) = hidden {
            let value = match answer.state {
                State::Full(_) => Hidden::Full,
                State::Empty => Hidden::Empty,
                State::Moved(id) => Hidden::Moved(h.events[id].row),
            };
            Line::Shadow {
                name,
                value,
                spelling,
                by,
            }
        } else {
            match answer.state {
                State::Full(receipt) if var.ty.is_reference() => {
                    let direct = h.shared.references[&receipt].origin;
                    let target = match supplier(self.h, direct) {
                        Origin::Issue(_) => {
                            let owner = &f.bindings
                                [h.shared.referent(receipt).expect("referent of a loan")];
                            links.push(owner.token);
                            if let Kind::Mutable(ty) = &owner.ty {
                                if var.ty == Kind::STR {
                                    Referent::External(
                                        crate::steps::words::Ground::Str,
                                        owner.label.clone(),
                                    )
                                } else {
                                    Referent::External(ty.clone(), owner.label.clone())
                                }
                            } else if var.ty == Kind::STR {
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
                            Referent::External(kind.clone(), f.bindings[s].label.clone())
                        }
                        Origin::Literal => Referent::Literal,
                        Origin::Element(k) => {
                            let (crate::steps::words::Receipt::Element(copy), _) =
                                self.element_receipt(k)
                            else {
                                unreachable!()
                            };
                            let Call { path, .. } = h.events[k].action else {
                                unreachable!()
                            };
                            links.push(path);
                            Referent::Element(copy.owner)
                        }
                        origin @ Origin::Result(k) => {
                            let call = self.via(origin, &mut links).unwrap();
                            if matches!(direct, Origin::Issue(_)) {
                                Referent::Reborrow(call)
                            } else if var.ty == Kind::STR
                                && matches!(h.events[k].action,Call{ref result,..} if *result!=Kind::STR)
                            {
                                Referent::ResultSlice(call)
                            } else {
                                Referent::Result(call)
                            }
                        }
                    };
                    if var.ty.is_mutable_reference() {
                        Line::MutableReference(name, target)
                    } else {
                        Line::Reference(name, target)
                    }
                }
                State::Full(_) => Line::Full(name, var.ty.clone()),
                State::Empty => Line::Empty(name),
                State::Moved(id) => Line::Lost {
                    name,
                    line: h.events[id].row,
                },
            }
        };
        let claim = Claim::AtBreak(
            line,
            answer.permissions(h.shared.caller_bound.contains(&slot)),
        );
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
    Temporary { slot: Slot, statement: Site },
    Saving(branch::ResultSlot),
    Testing(branch::TestSlot),
    Test,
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
    unused: BTreeMap<Id, Fact>,
    losses: BTreeMap<Id, loss::Obstruction>,
    releases: &'a [Id],
}

fn release_order(h: &History, plan: &branch::Plan) -> Vec<Id> {
    let mut ids: Vec<_> = (0..h.shared.ends.len()).collect();
    ids.sort_by_key(|&id| {
        let end = &h.shared.ends[id];
        (end.at(&h.turns), plan.rank(h, end.issue))
    });
    ids
}

// The dashed or solid arrow on an arm dates the supply. A common
// adjustment can put the actual installation after the join. Keep
// that later date in the history, including for the end of a loan.
fn delivery_row(file: &File, h: &History, id: Id) -> usize {
    let e = &h.events[id];
    let (Some(leaf), Write { input, .. }) = (e.arm_value, &e.action) else {
        return e.row;
    };
    if !h.shared.references.contains_key(&id) {
        return e.row;
    }
    match input {
        Input::From(k) => h.events[*k].row,
        Input::Constant => {
            use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
            let mut at = leaf.start;
            for t in tokenize(file.snippet(leaf), FrontmatterAllowed::No) {
                let end = at + t.len as usize;
                if matches!(t.kind, TokenKind::Literal { .. }) {
                    return file.range(at, end).unwrap().first;
                }
                at = end;
            }
            unreachable!("missing string literal")
        }
        Input::Computed(_) => unreachable!("calculated address"),
    }
}

// A mark can lie above or below the row where its change happens.
// An assignment is dated by its operand but happens at the end of
// its statement. A loan ending there waits for it too. A macro
// borrows a name where it's written, but has its dot on the last
// row. A parameter belongs to the body, so nothing above the row of
// its brace settles it. The borrow checker skips code after a final return.
fn unsettled(
    file: &File,
    f: &Function,
    h: &History,
    losses: &BTreeMap<Id, loss::Obstruction>,
) -> Vec<Vec<(usize, usize)>> {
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
    for (id, e) in h.events.iter().enumerate() {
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
            Borrow { source, .. } if f.bindings.get(source.slot).is_some_and(|b| b.mutable) => {
                rows[source.slot].push((source.token.first, e.row));
            }
            // The old value can still be used in the operand, so
            // replacing it doesn't change the line.
            Write { target, .. } if !std::mem::replace(&mut full[target.slot], true) => {
                rows[target.slot].push((delivery_row(file, h, id), finish(target.token)));
            }
            _ => {}
        }
    }
    for end in &h.shared.ends {
        let owner = h.shared.loans[&end.issue].owner;
        let Some(last) = end.last() else { continue };
        let token = match h.events[last.after].action {
            Inspect { slot, .. } => f.bindings[slot].token,
            Write { target, .. } | Store { target, .. } => target.token,
            _ => continue,
        };
        // An exclusive reborrow stops even a shared use of the
        // pointer, whether or not that pointer can be reassigned.
        let exclusive = matches!(h.events[end.issue].action,
            Borrow { access, .. } if access.kind == BorrowKind::Mutable);
        if f.bindings
            .get(owner)
            .is_some_and(|b| exclusive || b.mutable)
        {
            rows[owner].push((h.events[last.after].row, finish(token)));
        }
    }
    for (&receipt, loss) in losses {
        let slot = h.shared.holder_slot(receipt);
        match (loss.dot, &loss.cause) {
            (Fact::Event(k), Change::Assignment | Change::Update) => {
                rows[slot].push((h.events[k].row, finish(loss.site)));
            }
            // A formatting argument can be borrowed before the
            // invocation's last row.
            (Fact::Event(k), Change::SharedBorrow) => {
                rows[slot].push((loss.site.first, h.events[k].row))
            }
            _ => (),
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
    builds: BTreeMap<Id, construction::Mount>,
) -> Body {
    let mut b = Body {
        owner,
        top: heading.first,
        bottom: f.body.block.last,
        columns: vec![],
        omitted: Default::default(),
        tokens: vec![],
        // The same written name identifies the call on the transfer,
        // at its return and in a later explanation of a lost address.
        calls: h
            .events
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let Call { path: site, .. } = e.action else {
                    return None;
                };
                Some((i, (path(file, site, f), site)))
            })
            .collect(),
        intervals: (0..f.bindings.len()).map(|_| vec![]).collect(),
        moments: vec![],
        branches: None,
    };
    let losses = loss::losses(file, f, h);
    let mut unsettled = unsettled(file, f, h, &losses);
    let mut stops = vec![BTreeMap::new(); f.bindings.len()];
    for (&id, loss) in &losses {
        stops[h.shared.holder_slot(id)].insert(id, loss.dot);
    }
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
            invalid: std::mem::take(&mut stops[slot]),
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
            invalid: BTreeMap::new(),
            hidden: vec![],
        });
        b.intervals.push(vec![]);
    }
    // Only the discards of entered statements appear in the
    // destruction stream. A loan uses its own producer's end.
    let statements: std::collections::BTreeSet<_> = h
        .closes
        .iter()
        .flat_map(|c| c.statements.iter().map(|s| s.end))
        .collect();
    let mut here = vec![];
    let mut lent = BTreeMap::new();
    for (i, (statement, kind, loan)) in plan.temporaries.values().enumerate() {
        let slot = b.columns.len();
        b.columns.push(Column {
            label: temporary(kind, i + 1),
            heading: vec![],
            scope: None,
            invalid: BTreeMap::new(),
            hidden: vec![],
            // No program can name it.
            unsettled: vec![(0, usize::MAX)],
        });
        b.intervals.push(vec![]);
        if *loan {
            lent.insert(statement.end, slot);
        } else if statements.contains(&statement.end) {
            here.push((slot, *statement));
        }
    }
    let mut dropped_here = here.into_iter();
    // A consumer occurs after the operation that supplies it, sometimes
    // many steps after. Record the relation once, then walk in producer order.
    let mut to = vec![Destination::Unused; h.events.len()];
    for t in &h.turns {
        if let Input::From(k) = t.input {
            to[k] = match plan.tested.get(&t.fork.extent.start) {
                _ if matches!(t.fork.arms[0].label, history::Label::Right(_)) => {
                    Destination::Calculation
                }
                Some(&place) => Destination::Testing(place),
                None => Destination::Test,
            };
        }
    }
    let mut dropped = vec![None; f.bindings.len()];
    for (id, e) in h.events.iter().enumerate() {
        match &e.action {
            // The implicit copy shares its single token with the write.
            Read {
                mode: Mode::Update, ..
            }
            | Load { implicit: true, .. } => {}
            Read { source, .. }
            | Borrow { source, .. }
            | Load { source, .. }
            | Mention { source, .. } => {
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
            Write { target, input } | Store { target, input, .. } => {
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
            Lend { value, site, .. } => {
                to[*value] = Destination::Temporary {
                    slot: lent[&site.end],
                    statement: *site,
                };
            }
            Drop {
                value,
                cause: Cause::Discard,
            } => {
                let (slot, statement) = dropped_here.next().expect("discard statement");
                to[*value] = Destination::Temporary { slot, statement };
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
    let releases = release_order(h, plan);
    debug_assert!(dropped_here.next().is_none());
    let mut book = Book {
        file,
        releases: &releases,
        f,
        h,
        body: b,
        plan,
        builds,
        unused: results::unused(h, &to),
        to,
        until,
        losses,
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
                // An added read can extend a different loan. The ink
                // on either side still owes the unedited state.
                actual: answer.interference.as_ref().map(|_| {
                    if answer.demands.is_empty() {
                        held(f, slot)
                    } else {
                        Brush::Double
                    }
                }),
                brush,
                word,
            });
        }
    }
    book.events(&dropped);
    // In p = &mut a the transfer itself can prevent another use
    // of the old p. If its receiving dot also bears that very
    // conflict, there is no stroke of the old value below it.
    // Keep the history and the explanation, only omit the cut.
    for dot in book.body.moments.iter().flat_map(|m| &m.dots) {
        if let Some(k) = dot.install {
            let cuts = &mut book.body.columns[dot.slot].invalid;
            if let Some((&old, &at)) = cuts.range(..k).next_back() {
                if at == dot.payment() {
                    cuts.remove(&old);
                }
            }
        }
    }
    book.group_results();
    book.body
}

impl Book<'_> {
    fn named(&self, slot: Slot, word: Word, after: Brush) -> Dot {
        Dot {
            slot,
            install: None,
            separate: false,
            through: false,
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
            Destination::Temporary { slot, .. } => (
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
            | Destination::Test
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
                } | DropThrough { .. }
            )
        })
    }

    fn receipt(&self, write: Id, target: Place, word: Word) -> Dot {
        let slot = target.slot;
        if matches!(self.h.events[write].action, Store { .. }) {
            let mut dot = self.starred(write, slot, word);
            dot.install = Some(write);
            dot.drop = self.replaced(write);
            return dot;
        }
        // A write can itself discharge loans through the old
        // pointer. Keep their ink to the payment on this very
        // operation, just as for an end on a call.
        let mut dot = self.named(slot, word, self.access(slot, (write, None)));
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
                    Port::Function(id) if self.unused.get(&id) == Some(&word.fact)
                        || self.h.shared.results.contains_key(&id) && self.copies_element(id) => {
                        // This sign still dates its arrow. The sentence
                        // describes the disposition of the result.
                        Word {
                            fact: Fact::Function(id),
                            ..self.result_word(id)
                        }
                    }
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
            m.column_input(id, row)
                .is_some_and(|a| matches!(a.word.fact, Fact::Event(k) if k + 1 == id && !self.plan.end_after(self.h,k)))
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
            if m.separate()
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
            self.h.shared.ends[self.releases[r]].at(&self.h.turns)
        });
        let mut brush = held(self.f, s);
        for (rank, &id) in self.releases.iter().enumerate() {
            let end = &self.h.shared.ends[id];
            if self.h.shared.loans[&end.issue].owner == s
                && (end.issue, usize::MAX) <= point
                && (point, at.1) < (end.at(&self.h.turns), Some(rank))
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
        still: Option<Remaining>,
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
            // Require one consecutive arrow per event, regardless of
            // how it obtained its input. A copy through a pointer
            // qualifies. An intervening release takes its own place
            // in this sequence, even if it concerns another column.
            if self.plan.end_after(self.h, i)
                || !m.column_input(call, row).is_some_and(|a| {
                    !a.moved && matches!(a.word.fact, Fact::Event(k) | Fact::Direct(k, _) if k == i)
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

    // All the restrictions killed by StorageDead(r) belong to
    // r's one closing dot. Link each source. A saved operand or
    // an implicit inspection may be the only remaining use.
    fn survives(&self, slot: Slot) -> Option<Word> {
        if !self.f.bindings[slot].ty.is_mutable_reference() {
            return None;
        }
        let h = self.h;
        let (first, end) = h.shared.ends.iter().enumerate().find(|(_, e)| {
            e.last()
                .is_some_and(|u| matches!(u.by, Holder::Storage {slot: s,..} if s == slot))
        })?;
        let issue = end.issue;
        let end = end.last()?;
        let issues: Vec<_> = h.shared.ends[first..]
            .iter()
            .take_while(|e| e.last().is_some_and(|u| u.after == end.after))
            .map(|e| e.issue)
            .collect();
        let root = h.shared.lineage(issue).last().unwrap();
        let base = &self.f.bindings[h.shared.loans[&root].owner];
        let owner = (!base.ty.is_mutable_reference()).then(|| base.label.clone());
        let mut keep = std::collections::BTreeSet::new();
        let retained = |id| issues.iter().any(|&k| h.shared.carries(id, k));
        for (&id, &turn) in h.shared.carried.range(..end.after) {
            if h.turns[turn].start > end.after && retained(id) {
                keep.insert(h.shared.holder_slot(id));
            }
        }
        let mut used = std::collections::BTreeSet::new();
        for e in &h.events[end.after + 1..] {
            // Both a use of the value and a mention of its place
            // can require the lifetime. Only the former warrants
            // "is still used" on this visit.
            let (receipt, value) = match e.action {
                Read { receipt, .. }
                | Borrow { receipt, .. }
                | Load { receipt, .. }
                | Store { receipt, .. }
                | DropThrough { receipt, .. } => (receipt, true),
                Mention {
                    receipt, former, ..
                } => match receipt.or(former) {
                    Some(k) => (k, false),
                    None => continue,
                },
                _ => continue,
            };
            if receipt < end.after && retained(receipt) {
                let slot = h.shared.holder_slot(receipt);
                keep.insert(slot);
                if value {
                    used.insert(slot);
                }
            }
        }
        let held = keep
            .iter()
            .map(|&s| self.f.bindings[s].label.clone())
            .collect();
        let mut pending: std::collections::BTreeSet<_> = h
            .shared
            .arguments
            .range(..end.after)
            .filter_map(|(_, arg)| {
                (arg.call > end.after
                    && h.shared
                        .kept(arg)
                        .any(|issue| issues.binary_search(&issue).is_ok()))
                .then_some(arg.call)
            })
            .collect();
        for (_, p) in h.shared.enclosed.range(..end.after) {
            if p.last <= end.after || !p.issues.iter().any(|k| issues.binary_search(k).is_ok()) {
                continue;
            }
            match p.by {
                Holder::Argument { call, .. } => {
                    pending.insert(call);
                }
                Holder::Contribution { build, .. } => {
                    pending.insert(build);
                }
                _ => {}
            }
        }
        let waiting = pending
            .iter()
            .map(|k| match self.builds.get(k) {
                Some(construction::Mount::Number(n)) => format!("◇{n}"),
                _ => self.body.calls[k].0.clone(),
            })
            .collect();
        let claim = Claim::Survives {
            possible: false,
            owners: vec![owner],
            lifetime: used != keep,
            held,
            waiting,
        };
        let mut word = Word::new(Fact::Storage(first, issues.len()), claim, base.token);
        for k in issues {
            let Borrow { source, .. } = h.events[k].action else {
                unreachable!()
            };
            word = word.also(source.token);
        }
        for s in keep {
            word = word.also(self.f.bindings[s].token)
        }
        for k in pending {
            word = word.also(argument(h, k))
        }
        Some(word)
    }

    fn qualifier(
        &self,
        t: &history::Turn,
        row: usize,
        mut slots: impl Iterator<Item = Slot>,
    ) -> Option<crate::steps::words::Alternative> {
        use crate::steps::words::Alternative;
        slots
            .any(|s| self.plan.last_read.get(&s).is_some_and(|&k| k > row))
            .then(|| match t.fork.arms[t.arm].label {
                history::Label::Case { .. } => Alternative::Arm,
                _ => Alternative::Branch,
            })
    }

    fn release(&mut self, rank: usize, id: Id, end: &history::LoanEnd) {
        let issue = end.issue;
        let owner = self.h.shared.loans[&issue].owner;
        let point = end.at(&self.h.turns);
        let after = self.access(owner, (point.0, Some(rank)));
        let direct = end
            .last()
            .is_some_and(|u| matches!(u.by, Holder::Argument { operand, .. } if operand == issue));
        // Test the state after the whole operation. Two arrows on
        // separate tracks can end at the very same return.
        // Name the place that stays borrowed from the remaining
        // issue, independently of the place being released.
        let still = self.h.shared.ends.iter().find_map(|other| {
            if (other.issue, usize::MAX) > point || other.at(&self.h.turns) <= point {
                return None;
            }
            let Borrow { source, access, .. } = self.h.events[other.issue].action else {
                unreachable!("end without an issue")
            };
            (source.slot == owner).then(|| Remaining {
                place: access.place(),
                possible: false,
            })
        });
        if direct && self.join_return(id, end, owner, after, still) {
            return;
        }
        // The short return sentence names this particular borrow.
        // Its extra clause, if present, describes the whole point.
        let still = still.map(|r| Remaining {
            possible: !self.plan.after.certain(self.h, end, owner, r.place),
            ..r
        });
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
            let detached = departed
                .iter()
                .any(|r| r.receipt.is_none_or(|k| !self.h.shared.carries(k, issue)));
            let (next, write) = self
                .plan
                .after
                .next(self.h, end, departed.iter().map(|r| r.slot));
            let claim = if detached {
                Claim::Ends {
                    reset: false,
                    access,
                    owner: label,
                    still,
                }
            } else {
                Claim::Away {
                    next,
                    here: self.qualifier(t, end.row(self.h), departed.iter().map(|r| r.slot)),
                    access,
                    names,
                    owner: label,
                    still,
                }
            };
            let mut word = Word::new(Fact::Release(id), claim, token).also(source.token);
            for r in departed {
                word = word.also(self.f.bindings[r.slot].token);
                for &site in &r.uses {
                    word = word.also(site);
                }
            }
            if detached {
                let dot = self.named(owner, word, after);
                self.body
                    .moments
                    .push(Moment::dots(end.row(self.h), vec![dot]));
                return;
            }
            if let Some(token) = write {
                word = word.also(token);
            }
            let moved = self.h.events[..t.start].iter().any(|e|
                matches!(e.action,Read { receipt, mode: Mode::Move, .. } if Some(receipt) == keeper.receipt));
            let sender = if moved {
                Brush::Missing
            } else {
                held(self.f, keeper.slot)
            };
            let dots = vec![
                self.named(owner, word.clone(), after),
                self.named(keeper.slot, word.clone(), sender),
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
        let (next, write) = match end.last().unwrap().by {
            Holder::Named { slot, .. } => self.plan.after.next(self.h, end, std::iter::once(slot)),
            _ => (crate::steps::words::NextValue::None, None),
        };
        let end = end.last().unwrap();
        let (from, claim) = match end.by {
            Holder::Storage { .. } => return, // paid on the pointer's closing dot
            Holder::Replaced { slot, .. } | Holder::Parameter { slot } => {
                let reset = matches!(end.by, Holder::Replaced { .. });
                let word = Word::new(
                    Fact::Release(id),
                    Claim::Ends {
                        access,
                        owner: label,
                        still,
                        reset,
                    },
                    last_use(self.f, self.h, end.after),
                )
                .also(source.token)
                .also(self.f.bindings[slot].token);
                let dot = self.named(owner, word, after);
                self.body
                    .moments
                    .push(Moment::dots(self.h.events[end.after].row, vec![dot]));
                return;
            }
            Holder::Tested { call } => (
                Port::Function(call),
                Claim::Ends {
                    reset: false,
                    access,
                    owner: label,
                    still,
                },
            ),
            Holder::Element { call } => (
                Port::Function(call),
                Claim::AfterCopy {
                    owner: label,
                    still,
                },
            ),
            Holder::Lifetime {
                slot,
                argument: input,
                ..
            } => {
                let mut word = Word::new(
                    Fact::Release(id),
                    Claim::Ends {
                        reset: false,
                        access,
                        owner: label,
                        still,
                    },
                    last_use(self.f, self.h, end.after),
                )
                .also(source.token)
                .also(self.f.bindings[slot].token);
                if let Some((operand, _)) = input {
                    word = word.also(argument(self.h, operand));
                }
                let dot = self.named(owner, word, after);
                self.body
                    .moments
                    .push(Moment::dots(self.h.events[end.after].row, vec![dot]));
                return;
            }
            Holder::Contribution { build, .. } => {
                let construction::Mount::Number(number) = self.builds[&build] else {
                    unreachable!()
                };
                (
                    Port::Build(build, number),
                    Claim::AssemblyEnd {
                        number,
                        owner: label,
                        access,
                        still,
                    },
                )
            }
            Holder::Named { slot: s, .. } => (
                Port::Column(s),
                Claim::Release {
                    next,
                    access,
                    here: self
                        .h
                        .turns
                        .iter()
                        .rev()
                        .find(|t| (t.start..t.end).contains(&end.after))
                        .and_then(|t| {
                            self.qualifier(t, self.h.events[end.after].row, std::iter::once(s))
                        }),
                    still,
                    last: self.body.columns[s].label.clone(),
                    line: self.h.events[end.after].row,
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
        if let Some(token) = write {
            word = word.also(token);
        }
        if let Holder::Argument { call, .. } = end.by {
            let shared = &self.h.shared;
            let mut operands = std::collections::BTreeSet::new();
            for (&arg, w) in &shared.arguments {
                if w.call == call && shared.kept(w).any(|k| k == issue) {
                    operands.insert(arg);
                }
            }
            for (&arg, held) in &shared.enclosed {
                if matches!(held.by, Holder::Argument{call:c,..} if c==call)
                    && held.issues.contains(&issue)
                {
                    operands.insert(arg);
                }
            }
            for arg in operands {
                word = word.also(argument(self.h, arg));
            }
        }
        let mut dots = vec![self.named(owner, word.clone(), after)];
        let row = self.h.events[end.after].row;
        match end.by {
            Holder::Named { slot: s, .. } => {
                let brush = if matches!(
                    self.h.events[end.after].action,
                    Read {
                        mode: Mode::Move,
                        ..
                    } | Mention { receipt: None, .. }
                ) {
                    Brush::Missing
                } else {
                    self.access(s, (end.after, Some(rank)))
                };
                dots.push(self.named(s, word.clone(), brush))
            }
            // For a direct immutable address the outgoing arrow
            // already states the duration. A separate mutable end
            // shows which call had the exclusive access.
            Holder::Argument { .. } if direct && access.kind == BorrowKind::Shared => {
                self.body.moments.push(Moment::dots(row, dots));
                return;
            }
            Holder::Element { .. } | Holder::Tested { .. } => {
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
            if let Port::Column(s) = from {
                if self.plan.marked_reads.contains(&(s, token.start)) {
                    let word = Word::new(
                        Fact::Event(id),
                        Claim::Read(self.f.bindings[s].label.clone()),
                        token,
                    );
                    let dot = self.named(s, word, self.access(s, (id, None)));
                    self.body.moments.push(Moment::dots(row, vec![dot]));
                }
            }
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
        if let Destination::Unused | Destination::Test = receiver {
            match from {
                Port::Column(slot) => {
                    let name = self.body.columns[slot].label.clone();
                    let (claim, after) = if matches!(receiver, Destination::Test) {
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
        // A copy from a star, into one, or both is still just
        // one value transfer. Link local owners in the same order
        // as the two written operands.
        let (dest, to, site) = self.destination(receiver);
        let load = matches!(self.h.events[id].action, Load { .. });
        let word = if let Read {
            source,
            mode: Mode::Field(field),
            ..
        } = &self.h.events[id].action
        {
            Word::new(
                Fact::Event(id),
                Claim::FieldBorrow {
                    place: format!("{}.{}", self.body.columns[source.slot].label, field.name),
                    as_slice: self.h.shared.slices.contains(&id),
                },
                token,
            )
            .also(field.token)
        } else if matches!(from, Port::Function(_)) && ty.is_reference() {
            self.result_word(id)
        } else {
            let store = match receiver {
                Destination::Store(w, p) if matches!(self.h.events[w].action, Store { .. }) => {
                    Some((w, p))
                }
                _ => None,
            };
            let claim = match (store, from) {
                (Some((w, p)), _) => {
                    let src = match from {
                        Port::Column(s) if load => WriteFrom::Through(self.pointed(id, s)),
                        Port::Column(s) => WriteFrom::Binding(self.body.columns[s].label.clone()),
                        Port::Function(i) => WriteFrom::Call(self.body.calls[&i].0.clone()),
                        _ => unreachable!(),
                    };
                    Claim::IndirectWrite(self.pointed(w, p.slot), ty.clone(), src)
                }
                (None, Port::Column(s)) if load => {
                    Claim::IndirectCopy(self.pointed(id, s), ReadFor::Transfer(to))
                }
                (None, Port::Column(s)) => {
                    let name = self.body.columns[s].label.clone();
                    let to = match dest {
                        Port::Function(call)
                            if self.unused.get(&call) == Some(&Fact::Event(id)) =>
                        {
                            To::DiscardingCall(self.body.calls[&call].0.clone())
                        }
                        _ => to,
                    };
                    let index = match dest {
                        Port::Function(i) => match &self.h.events[i].action {
                            Call {
                                args, path, range, ..
                            } if self.file.snippet(*path).starts_with('[') => {
                                Some((i, args, *range))
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    if moved {
                        Claim::Move(name, to)
                    } else if let Some((call, args, range)) = index {
                        if matches!(
                            self.h.events[id].action,
                            Read {
                                mode: Mode::Share,
                                ..
                            }
                        ) {
                            if self.copies_element(call) {
                                Claim::IndexRead(name)
                            } else {
                                Claim::IndexThrough(name)
                            }
                        } else if let Some(bounds) = range {
                            let end = matches!(bounds, SliceRange::To)
                                || bounds == SliceRange::Between
                                    && args.last() == Some(&Input::From(id));
                            Claim::Bound { name, end }
                        } else if self.copies_element(call) {
                            Claim::IndexKey(name)
                        } else {
                            Claim::Copy(name, to)
                        }
                    } else if self.h.shared.slices.contains(&id) {
                        Claim::SliceRead(name, to)
                    } else if let (
                        Port::Column(q),
                        Read {
                            mode: Mode::Share, ..
                        },
                    ) = (dest, &self.h.events[id].action)
                    {
                        Claim::SameValue(self.body.columns[q].label.clone(), name)
                    } else {
                        Claim::Copy(name, to)
                    }
                }
                (None, Port::Function(i)) if ty.marked_result() => {
                    Claim::Result(self.body.calls[&i].0.clone(), ty.clone(), to)
                }
                (None, Port::Function(_)) if matches!(receiver, Destination::Saving(_)) => {
                    Claim::Provides(ty.clone())
                }
                (None, Port::Function(_)) => match to {
                    To::Caller => Claim::Return(ty.clone()),
                    To::Named(name) | To::DiscardingCall(name) => Claim::Assigned(name, ty.clone()),
                },
                _ => unreachable!("only reads and calls supply a pending result"),
            };
            let mut word = Word::new(Fact::Event(id), claim, token);
            if let Some(site) = site {
                word = word.also(site);
            }
            if load {
                word = self.link_owner(id, word);
            }
            if let Some((write, _)) = store {
                word = self.link_owner(write, word);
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
            if load {
                dots.push(self.starred(id, s, word.clone()));
            } else if from != dest {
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
            Destination::Temporary { slot, .. } => {
                dots.push(self.named(slot, word.clone(), Brush::Double))
            }
            Destination::Saving(r) => dots.push(self.named(r.slot, word.clone(), Brush::Waiting)),
            _ => {}
        }
        self.transfer(row, from, dest, moved, word, dots);
    }

    // A mutable reference may be saved across a block close. If
    // any mark or row separates the two events, give each end a
    // dot and link both to the source, declaration and closing brace.
    fn block_transfer(&self, id: Id) -> Option<Dot> {
        let h = self.h;
        let (k, write, p) = match (self.to[id], &h.events[id].action) {
            (Destination::Store(w, p), Read { .. } | Borrow { .. }) => (id, w, p),
            (
                _,
                Write {
                    target,
                    input: Input::From(k),
                },
            ) => (*k, id, *target),
            _ => return None,
        };
        let dest = &self.f.bindings[p.slot];
        if !dest.ty.is_mutable_reference()
            || h.events[write].arm_value.is_some()
            || p.token != dest.token
            || (k + 1 == write
                && h.events[k].row == h.events[write].row
                && h.departures().all(|c| c.cut != write))
        {
            return None;
        }
        let (source, loan) = match h.events[k].action {
            Read {
                source,
                mode: Mode::Move,
                ..
            } => (source, None),
            Borrow { source, access, .. } => (source, Some(access)),
            _ => unreachable!(),
        };
        let close = h
            .closes
            .iter()
            .rev()
            .find(|c| c.cut == write)
            .expect("an indirect installation follows its block");
        let name = dest.label.clone();
        let claim = if id == k {
            Claim::OutOfBlock {
                source: self.f.bindings[source.slot].label.clone(),
                name,
                loan,
            }
        } else {
            Claim::FromBlock {
                name,
                line: h.events[k].row,
            }
        };
        let word = Word::new(Fact::Event(id), claim, source.token)
            .also(p.token)
            .also(last_byte(close.block));
        Some(if id == k {
            let after = if loan.is_some() {
                self.access(source.slot, (k, None))
            } else {
                Brush::Missing
            };
            self.named(source.slot, word, after)
        } else {
            self.receipt(write, p, word)
        })
    }

    fn events(&mut self, dropped: &[Option<Id>]) {
        let f = self.f;
        let h = self.h;
        let mut closes = h.departures().peekable();
        let mut constants = construction::constants(h).into_iter().peekable();
        let mut ends = self.releases.iter().copied().enumerate().peekable();
        for id in 0..=h.events.len() {
            while let Some((rank, release)) =
                ends.next_if(|&(_, k)| h.shared.ends[k].at(&h.turns) < (id, usize::MAX))
            {
                self.release(rank, release, &h.shared.ends[release]);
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
                        separate: false,
                        through: false,
                        words: std::iter::once(Word::new(
                            Fact::End(slot),
                            claim,
                            last_byte(end.block),
                        ))
                        .chain(self.survives(slot))
                        .collect(),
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
            let row = delivery_row(self.file, h, id);
            if let Some(dot) = self.block_transfer(id) {
                self.body.moments.push(Moment::dots(row, vec![dot]));
                continue;
            }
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
                    ..
                } => {
                    let s = source.slot;
                    let var = &f.bindings[s];
                    let claim = Claim::Mention {
                        name: var.label.clone(),
                        reference: var.ty.is_reference(),
                        pointer_moves: var.ty.is_mutable_reference(),
                    };
                    let word = Word::new(fact, claim, source.token).also(*pattern);
                    let after = if receipt.is_some() {
                        self.access(s, (id, None))
                    } else {
                        Brush::Missing
                    };
                    self.named(s, word, after)
                }
                Inspect { .. } | InspectResult { .. } | Retire { .. } => continue,
                Complete { call } => {
                    let (name, path) = &self.body.calls[call];
                    if self.plan.starts.contains(&path.start) {
                        let mut word = Word::new(fact, Claim::CallStarts(name.clone()), *path);
                        for (&arg, waiting) in &h.shared.arguments {
                            if waiting.call == *call {
                                if let Borrow { source, access, .. } = h.events[arg].action {
                                    if access.kind == BorrowKind::Reserved {
                                        word = word.also(source.token);
                                    }
                                }
                            }
                        }
                        let mut m = Moment::dots(row, vec![]);
                        m.signs.push(Sign {
                            port: Port::Function(*call),
                            words: vec![word],
                        });
                        self.body.moments.push(m);
                    }
                    let Call { args, .. } = &h.events[*call].action else {
                        unreachable!()
                    };
                    if let Some(Input::From(k)) = args.first() {
                        if let Lend {
                            value,
                            site,
                            access,
                        } = h.events[*k].action
                        {
                            if access.kind == BorrowKind::Reserved {
                                let Destination::Temporary { slot, .. } = self.to[value] else {
                                    unreachable!()
                                };
                                let (name, path) = &self.body.calls[call];
                                let claim = Claim::Returned {
                                    unused: false,
                                    access,
                                    still: None,
                                    call: name.clone(),
                                    owner: self.body.columns[slot].label.clone(),
                                };
                                let word = Word::new(fact, claim, *path).also(site);
                                let mut dot = self.named(slot, word.clone(), Brush::Double);
                                dot.separate = true;
                                self.transfer(
                                    row,
                                    Port::Function(*call),
                                    Port::Column(slot),
                                    false,
                                    word,
                                    vec![dot],
                                );
                            }
                        }
                    }
                    continue;
                }
                Lend {
                    value,
                    site,
                    access,
                } => {
                    let Destination::Temporary { slot, .. } = self.to[*value] else {
                        unreachable!()
                    };
                    let Destination::Argument(call) = self.to[id] else {
                        unreachable!()
                    };
                    let (name, path) = &self.body.calls[&call];
                    let claim = Claim::CallBorrow {
                        access: *access,
                        owner: self.body.columns[slot].label.clone(),
                        call: name.clone(),
                        readers: None,
                        separate_end: false,
                        as_slice: h.shared.slices.contains(&id),
                        result: None,
                        weakened: access.kind == BorrowKind::Mutable && h.shared_input(call, id),
                        joined: false,
                        still: None,
                    };
                    let word = Word::new(fact, claim, *site).also(*path);
                    let mut dot = self.named(slot, word.clone(), Brush::Double);
                    dot.separate = true;
                    self.transfer(
                        row,
                        Port::Column(slot),
                        Port::Function(call),
                        false,
                        word,
                        vec![dot],
                    );
                    continue;
                }
                Borrow { source, access, .. } => {
                    if let Destination::Caller = self.to[id] {
                        let name = f.bindings[source.slot].label.clone();
                        let word = Word::new(fact, Claim::ReturnBorrow(name), source.token);
                        let dot = self.named(source.slot, word.clone(), Brush::Missing);
                        self.transfer(
                            row,
                            Port::Column(source.slot),
                            Port::Caller,
                            false,
                            word,
                            vec![dot],
                        );
                        continue;
                    }
                    if let Destination::Argument(call) = self.to[id] {
                        let word = self.sent(id, *source, call);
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
                        access: *access,
                        weakened: access.kind == BorrowKind::Mutable
                            && !f.bindings[p.slot].ty.is_mutable_reference(),
                        name: f.bindings[p.slot].label.clone(),
                        owner: f.bindings[source.slot].label.clone(),
                    };
                    let word = Word::new(fact, claim, source.token).also(p.token);
                    // As for any self-transfer, the outgoing
                    // arrow and the one receiving dot have
                    // different jobs even in a single column.
                    let mut dots = vec![];
                    if p.slot != source.slot {
                        dots.push(self.named(
                            source.slot,
                            word.clone(),
                            self.access(source.slot, (id, None)),
                        ));
                    }
                    dots.push(self.receipt(write, p, word.clone()));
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
                Load { source, result, .. } => {
                    if let Some(dot) = self.lone_star(id, *source) {
                        dot
                    } else {
                        self.supply(id, Port::Column(source.slot), source.token, result);
                        continue;
                    }
                }
                Store { target, input, .. } | Write { target, input } if matches!(input, Input::From(k) if self.separate(*k,id,*target)) => {
                    self.receive_copy(id, *target, input)
                }
                Store {
                    target,
                    input: input @ (Input::Constant | Input::Computed(_)),
                    ..
                } => self.store_result(id, *target, input),
                Read { source, .. } => {
                    self.supply(
                        id,
                        Port::Column(source.slot),
                        source.token,
                        &f.bindings[source.slot].ty,
                    );
                    continue;
                }
                Write {
                    target,
                    input: Input::From(k),
                } if *k + 1 < id
                    && f.bindings[target.slot].ty == Kind::UNIT
                    && matches!(h.events[*k].action, Call { .. }) =>
                {
                    let (_, path) = &self.body.calls[k];
                    let name = f.bindings[target.slot].label.clone();
                    let word = Word::new(fact, Claim::Assigned(name, Kind::UNIT), *path)
                        .also(target.token);
                    let dot = self.receipt(id, *target, word.clone());
                    self.transfer(
                        row,
                        Port::Function(*k),
                        Port::Column(target.slot),
                        false,
                        word,
                        vec![dot],
                    );
                    continue;
                }
                Call { path, result, .. } => {
                    if *result == Kind::UNIT
                        && matches!(self.to[id],Destination::Store(w,_) if id+1<w)
                    {
                        continue;
                    }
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
                        separate: false,
                        through: false,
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
                Unused { .. } => continue,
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
                        separate: false,
                        through: false,
                        words: vec![word],
                        drop: Some(id),
                        after: None,
                    }
                }
                Drop {
                    value,
                    cause: Cause::Discard,
                }
                | EndTemporary { value, .. } => {
                    let Destination::Temporary { slot, statement } = self.to[*value] else {
                        unreachable!("discard has a column")
                    };
                    let end = Claim::TemporaryEnd(
                        h.supplied(f, *value).unwrap().clone(),
                        slot - f.bindings.len() - self.plan.columns.len() + 1,
                    );
                    let (token, dropped) = match e.action {
                        EndTemporary { end, dropped, .. } => {
                            let (start, _) =
                                self.file.text[..end].char_indices().next_back().unwrap();
                            (self.file.range(start, end).unwrap(), dropped)
                        }
                        _ => (last_byte(statement), true),
                    };
                    Dot {
                        slot,
                        install: None,
                        separate: matches!(e.action, EndTemporary { .. }),
                        through: false,
                        words: vec![Word::new(fact, end, token)],
                        drop: dropped.then_some(id),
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
                            _ if result.logical().is_some() => result.site,
                            _ => unreachable!("value without a named source"),
                        }
                    });
                    let word = Word::new(fact, Claim::Return(f.result.clone()), site);
                    self.transfer(row, Port::Literal, Port::Caller, false, word, vec![]);
                    continue;
                }
                // The supplying transfer, replacement dot or closing
                // dot already accounts for these instructions.
                Compute { .. }
                | Save { .. }
                | Return { .. }
                | Drop { .. }
                | Store { .. }
                | DropThrough { .. } => continue,
            };
            self.body.moments.push(Moment::dots(row, vec![dot]));
        }
    }
}
