//! Give each transfer its destination and each drop its own place on
//! a dot. This pass has no coordinates or compiler queries.
pub(super) mod construction;
mod elements;
mod indirect;
mod lifetime;
pub(super) mod loss;
mod results;
pub(super) use results::result_inputs;
mod stretches;

use super::{model::*, *};
use crate::steps::words::{
    temporary, BorrowKind, BranchName, Change, Claim, EndCause, Exit, Hidden, Line, Pointee,
    ReadFor, Referent, Remaining, Stretch, To, WriteFrom,
};
use crate::steps::written::{Form, Place};
use history::{Action::*, Cause, End, Holder, Input, Mode, Origin, SliceRange, State};

// A loan can keep an earlier loan alive without pointing to
// the same place. Stop at the first call on the receipt chain.
pub(super) fn supplier(h: &History, mut origin: Origin) -> Origin {
    let shared = &h.shared;
    while let Origin::Issue(k) = origin {
        let loan = &shared.loans[&k];
        if loan.parents.is_empty() {
            break;
        }
        origin = shared.references[&loan.receipt].origin;
    }
    origin
}

pub(super) fn result_loans(h: &History, call: Id) -> std::collections::BTreeSet<Id> {
    let mut found = h.shared.results[&call]
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if let Some(loans) = h.shared.opened.get(&call) {
        for &issue in loans {
            if issue < call
                && !h
                    .shared
                    .ends
                    .iter()
                    .any(|e| e.issue == issue && e.at(&h.turns).0 < call)
            {
                found.insert(issue);
            }
        }
    }
    found
}

pub(super) fn result_owners(f: &Function, h: &History, call: Id) -> Vec<String> {
    let mut owners = vec![];
    for k in result_loans(h, call) {
        let owner = h.shared.loans[&k].owner;
        let Borrow { access, .. } = h.events[k].action else {
            unreachable!()
        };
        let label = access.target(&f.bindings[owner].label);
        if !owners.contains(&label) {
            owners.push(label);
        }
    }
    owners
}

pub(super) fn path(file: &File, site: Site, f: &Function) -> String {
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
    // A subscript can span rows and contain comments. Keep the
    // compact spelling of an ordinary key. Other expressions keep
    // their links to the full source, including both brackets.
    if text.starts_with('[') {
        return if name.chars().count() <= 40
            && name
                .chars()
                .all(|ch| ch.is_alphanumeric() || "_#.[]()+-*".contains(ch))
        {
            name
        } else {
            "[…]".into()
        };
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

pub(super) fn call_name(
    file: &File,
    f: &Function,
    h: &History,
    site: Site,
    args: &[Input],
) -> String {
    let mut name = path(file, site, f);
    if name.starts_with('[') {
        let Input::From(base) = args[0] else {
            unreachable!("subscript without a receiver")
        };
        let place = match h.events[base].action {
            Borrow { source, .. } | Read { source, .. } => source,
            _ => unreachable!("indexed name"),
        };
        name.insert_str(0, &f.bindings[place.slot].label);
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
        PrepareList { head } => head,
        Save {
            input: Input::From(k),
            ..
        } => argument(h, k),
        Save {
            input: Input::Constant,
            ..
        } => h.events[operand].arm_value.expect("selected literal"),
        ref a @ Compute { .. } => argument(h, a.reference_element().expect("stored reference")),
        _ => unreachable!("saved reference operand"),
    }
}

// Keep the identifying name even when a write or inspection
// finishes later. The last token of its right side supplies
// the second link on the row the sentence actually names.
struct Demand {
    site: Site,
    end: usize,
    operand: Option<Site>,
}

impl Demand {
    fn finish(&self, file: &File) -> Option<Site> {
        self.operand.map(|rhs| file.final_token(rhs))
    }

    fn release(&self, file: &File, id: Id, claim: Claim, issue: Site) -> Word {
        let word = Word::new(Fact::Release(id), claim, self.site).also(issue);
        self.finish(file).into_iter().fold(word, Word::also)
    }
}

fn demand(f: &Function, h: &History, id: Id) -> Demand {
    let e = &h.events[id];
    let site = match e.action {
        Read { source, .. }
        | Mention { source, .. }
        | Load {
            source,
            implicit: false,
            ..
        } => source.token,
        Write { target, .. } | Store { target, .. } => target.token,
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
        PrepareList { head } => head,
        _ => unreachable!("last demand for a local reference"),
    };
    let operand = if site.last == e.row {
        None
    } else {
        match e.action {
            Inspect { receipt, .. } => {
                let Write { rhs, .. } = h.events[receipt].action else {
                    unreachable!("receipt of a completed initializer")
                };
                Some(rhs)
            }
            // For a copied element the installation itself uses
            // the index loan. No inspection follows the copy.
            Write {
                target,
                input: Input::From(call),
                ..
            } if !f.bindings[target.slot].ty.is_reference()
                && h.shared.results.contains_key(&call) =>
            {
                let Call { path, .. } = h.events[call].action else {
                    unreachable!("copied element")
                };
                Some(path)
            }
            Write { rhs, .. } | Store { rhs, .. } => Some(rhs),
            Load { base_end, .. } => Some(Site {
                end: base_end,
                last: e.row,
                ..site
            }),
            _ => None,
        }
    };
    Demand {
        site,
        end: e.row,
        operand,
    }
}

impl Book<'_> {
    // Follow the names of each shared loan back through the copies.
    // A saved argument can itself be a copy. Several trails can share
    // a prefix. Reach each requested issue but link a receipt only once.
    fn suppliers(&self, demands: &[history::Demand], links: &mut Vec<Site>) {
        let events = &self.h.events;
        let mut names = std::collections::BTreeSet::new();
        let mut followed = std::collections::BTreeSet::new();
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
                Holder::Result | Holder::Lifetime { .. } | Holder::Parameter { .. } => continue,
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
            while followed.insert((receipt, d.issue)) {
                names.insert(receipt);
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
                // A shared loan can also be required by a mutable
                // result. Follow later reborrows to the name of that
                // result, just as for a copy of the shared address.
                receipt = match events[i].action {
                    Read { receipt, .. } | Borrow { receipt, .. } => receipt,
                    _ => unreachable!("missing reference source"),
                };
            }
        }
        for id in names {
            let Write {
                target,
                input: Input::From(i),
                ..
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
    fn reader_links(&self, id: Id, call: Id, links: &mut Vec<Site>) {
        let h = self.h;
        let Some(earlier) = h.shared.at_reservation.get(&id) else {
            return;
        };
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
            }
            | Mention {
                source,
                receipt: Some(receipt),
                ..
            } = e.action
            {
                reads.insert(receipt, source.token);
            }
        }
        for &d in earlier {
            let issue = d.issue;
            let receipt = match d.by {
                Holder::Named { receipt, .. } => receipt,
                Holder::Lifetime {
                    receipt: Some(r),
                    argument: None,
                    ..
                } => {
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
                links.push(self.f.bindings[slot].token);
            }
            let end = &h.shared.ends[self.view.until()[&issue]];
            // The reservation precedes the choice. A holder may be
            // used only on another arm, even if a copy keeps the
            // same loan here. Join the sites over visits later.
            links.extend(reads.get(&receipt).copied());
            match &end.point {
                End::Entry { turn, .. } => {
                    let t = &h.turns[*turn];
                    links.push(branch::entrance(self.file, &t.fork, t.arm).1);
                }
                End::Use(last) => {
                    let use_ = demand(self.f, h, last.after);
                    links.push(use_.site);
                    links.extend(use_.finish(self.file));
                }
            }
        }
        self.suppliers(earlier, links);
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
                        for other in result_loans(h, id) {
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
                            alternatives: vec![],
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
            // The need and the dates come from the same table
            // used for the common sentence. Link each local demand
            // here, before combining any recipient's evidence.
            let (restrictions, several, end) = self.view.needs(f, gap_id, slot);
            for d in &answer.demands {
                match d.by {
                    Holder::Tested { .. }
                    | Holder::Element { .. }
                    | Holder::Storage { .. }
                    | Holder::Replaced { .. } => {
                        unreachable!("end is not a keeper")
                    }
                    Holder::Result => links.extend([
                        argument(h, d.issue),
                        f.return_type.expect("return lifetime"),
                    ]),
                    Holder::Parameter { slot: s }
                    | Holder::Lifetime {
                        slot: s,
                        argument: None,
                        ..
                    } => {
                        links.extend([argument(h, d.issue), f.bindings[s].token]);
                    }
                    Holder::Named { slot: s, receipt } => {
                        links.push(f.bindings[s].token);
                        let Borrow { access, .. } = h.events[d.issue].action else {
                            unreachable!()
                        };
                        let Some(r) = h.shared.references.get(&receipt) else {
                            continue;
                        };
                        let origin = r.origin;
                        let from = if access.through {
                            origin
                        } else {
                            supplier(h, origin)
                        };
                        self.via(from, &mut links);
                    }
                    Holder::Contribution { operand, build } => {
                        links.extend([argument(h, operand), argument(h, build)]);
                    }
                    Holder::Lifetime {
                        argument: Some((operand, call)),
                        ..
                    }
                    | Holder::Argument { operand, call } => {
                        if matches!(d.by, Holder::Lifetime { .. }) {
                            links.push(argument(h, d.issue));
                        }
                        links.extend([argument(h, operand), body.calls[&call].1]);
                    }
                }
            }
            let until = end
                .map(|index| match h.shared.ends[index].requirement() {
                    history::Requirement::Caller => unreachable!("caller has no local date"),
                    history::Requirement::Use(k) => {
                        let last = demand(f, h, k);
                        links.push(last.site);
                        links.extend(last.finish(self.file));
                        last.end
                    }
                    history::Requirement::Entrance { turn } => {
                        let t = &h.turns[turn];
                        links.push(branch::entrance(self.file, &t.fork, t.arm).1);
                        t.fork.arms[t.arm]
                            .body
                            .map_or(t.fork.test.last, |b| b.first)
                    }
                })
                .into_iter()
                .collect();
            self.suppliers(&answer.demands, &mut links);
            let elements = self.element_loans(&h.gaps[gap_id], slot, &answer.demands, &mut links);
            let via = lifetime::via(h, &answer.demands).map(|s| {
                links.push(f.bindings[s].token);
                f.bindings[s].label.clone()
            });
            Line::Borrowed {
                elements,
                via,
                restrictions,
                owner: name,
                several,
                until,
                hidden,
            }
        } else if let Some((spelling, by)) = hidden {
            let value = match answer.state {
                State::Full(_) => Hidden::Full,
                State::Empty => Hidden::Empty,
                State::Moved(id) => Hidden::Moved(argument(h, id).first),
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
                        Origin::Literal if var.ty == Kind::STR => Referent::Literal,
                        Origin::Literal => Referent::Constant,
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
                            use crate::steps::words::{ElementRead, ElementUse, Ground};
                            let read = self.view.reference_read(k).unwrap_or_else(|| {
                                let Destination::Store(write, _) = self.to[k] else {
                                    unreachable!("reference without an installation")
                                };
                                write
                            });
                            let stored = match &h.events[read].action {
                                Compute { result, .. } => result,
                                Write { target, .. } => &self.f.bindings[target.slot].ty,
                                _ => unreachable!("missing element read"),
                            };
                            let converted =
                                var.ty == Kind::STR && *stored == Kind::Shared(Ground::String);
                            let how = if converted {
                                ElementRead::Slice
                            } else if matches!(copy.use_as, ElementUse::Copy(_)) {
                                ElementRead::Copy
                            } else {
                                ElementRead::Reference
                            };
                            Referent::Element(copy.owner, how)
                        }
                        origin @ Origin::Result(k) => {
                            let call = self.via(origin, &mut links).unwrap();
                            if matches!(direct, Origin::Issue(_)) || h.shared.weakens(k) {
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
                    line: argument(h, id).first,
                },
            }
        };
        let claim = Claim::AtBreak(line, self.view.rights(gap_id, slot));
        links.into_iter().fold(
            Word::new(Fact::Gap(gap_id, slot), claim, var.token),
            Word::also,
        )
    }
}

#[derive(Clone, Copy)]
pub(super) enum Destination {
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
    view: branch::View<'a>,
    builds: BTreeMap<Id, construction::Mount>,
    unused: &'a BTreeMap<Id, Fact>,
    losses: BTreeMap<Id, loss::Obstruction>,
    releases: &'a [Id],
}

fn statement_end(h: &History, token: Site) -> usize {
    h.closes
        .iter()
        .flat_map(|c| &c.statements)
        .filter(|s| s.start <= token.start && token.end <= s.end)
        .min_by_key(|s| s.end - s.start)
        .expect("an assignment is in a statement")
        .last
}

// Even after the last token a probe can extend an operand
// before its semicolon. In name = name followed by a lone ;
// putting a use after the RHS but inside the assignment observes
// the move before the write. Mask that ambiguity through the item.
// A formatting borrow can also precede its dot. A parameter only
// belongs to the body. Rust skips code after a final return.
fn unsettled(
    file: &File,
    f: &Function,
    view: branch::View<'_>,
    losses: &BTreeMap<Id, loss::Obstruction>,
) -> Vec<Vec<(usize, usize)>> {
    let h = view.history();
    let mut rows = vec![vec![]; f.bindings.len()];
    if let Some(end) = f.body.return_end() {
        rows.fill(vec![(end, f.body.block.last)]);
    }
    let finish = |token| statement_end(h, token);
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
                rows[target.slot].push((view.mark_row(file, id), finish(target.token)));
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
            Borrow { access, .. } if h.shared.at_cut(access,end.issue,last.after).kind == BorrowKind::Mutable);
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
            (Fact::Event(k), Change::SharedBorrow | Change::Formatting) => {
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
    view: branch::View<'_>,
) -> Body {
    let h = view.history();
    let plan = view.names();
    let mut b = Body {
        dividers: vec![],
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
                let Call {
                    path: site,
                    ref args,
                    ..
                } = e.action
                else {
                    return None;
                };
                Some((i, (call_name(file, f, h, site, args), site)))
            })
            .collect(),
        intervals: (0..f.bindings.len()).map(|_| vec![]).collect(),
        moments: vec![],
        branches: None,
    };
    let losses = loss::losses(file, f, h);
    let mut unsettled = unsettled(file, f, view, &losses);
    let mut stops = vec![BTreeMap::new(); f.bindings.len()];
    for (&id, loss) in &losses {
        stops[h.shared.holder_slot(id)].insert(id, loss.dot);
    }
    // A loss covered by a new receipt at the same stop
    // cannot cut a stroke belonging to the new occupant.
    for id in view.covered() {
        let slot = h.shared.references[&id].slot;
        assert!(stops[slot].remove(&id).is_some());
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
            let before = &f.bindings[old];
            let restore = (var.scope != before.scope).then_some(var.scope);
            b.columns[old].spelling = Some(Box::new(Word::new(
                Fact::Spelling(old),
                Claim::OtherBinding(before.spelling.clone()),
                before.token,
            )));
            b.columns[old]
                .hidden
                .push((var.declared, restore, view.declared_on(slot)));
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
            inside: Inside::default(),
            label,
            heading,
            scope,
            invalid: std::mem::take(&mut stops[slot]),
            hidden: vec![],
            spelling: None,
            unsettled: std::mem::take(&mut unsettled[slot]),
        });
        b.tokens.push((var.token, Port::Column(slot)));
    }

    for result in &plan.columns {
        b.columns.push(Column {
            inside: Inside::default(),
            label: result.label.clone(),
            heading: vec![result.heading.clone()],
            scope: None,
            unsettled: vec![],
            invalid: BTreeMap::new(),
            hidden: vec![],
            spelling: None,
        });
        b.intervals.push(vec![]);
    }
    for (i, (_, kind)) in view.names().temporary.iter().enumerate() {
        b.columns.push(Column {
            inside: Inside::default(),
            label: temporary(kind, i + 1),
            heading: vec![],
            scope: None,
            invalid: BTreeMap::new(),
            hidden: vec![],
            spelling: None,
            // No program can name it.
            unsettled: vec![(0, usize::MAX)],
        });
        b.intervals.push(vec![]);
    }
    let to = view.destinations();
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
                        format: Some(crate::steps::formatting::Consumer::Print(shape)),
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
            Call { path: site, .. } => b.tokens.push((*site, Port::Function(id))),
            Write { target, .. } | Store { target, .. }
                if target.token != f.bindings[target.slot].token =>
            {
                b.tokens.push((target.token, Port::Column(target.slot)));
            }
            _ => {}
        }
    }
    let mut book = Book {
        file,
        releases: view.releases(),
        f,
        h,
        body: b,
        view,
        builds: view.mounts(),
        unused: view.unused(),
        to,
        losses,
    };
    for (i, gap) in h.gaps.iter().enumerate() {
        for (&slot, answer) in gap.active.iter().zip(&gap.slots) {
            let word = book.explanation(i, slot, answer);
            let brush = if answer.invalid.is_some() || answer.demands.iter().any(|d| matches!(h.events[d.issue].action, Borrow { access, .. } if h.shared.at_cut(access,d.issue,gap.cut).kind==BorrowKind::Mutable)) {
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
                inline: gap.inline,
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
    book.events();
    book.stretches();
    book.body
}

impl Book<'_> {
    fn named(&self, slot: Slot, word: Word, after: Brush) -> Dot {
        Dot {
            slot,
            install: None,
            separate: false,
            paid: None,
            witnesses: Vec::new(),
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

    fn receipt(&self, write: Id, target: Place, word: Word) -> Dot {
        let slot = target.slot;
        if matches!(self.h.events[write].action, Store { .. }) {
            let mut dot = self.starred(write, slot, word);
            dot.install = Some(write);
            dot.drop = self.view.replacement(write);
            return dot;
        }
        // A write can itself discharge loans through the old
        // pointer. Keep their ink to the payment on this very
        // operation, just as for an end on a call.
        let mut dot = self.named(slot, word, self.access(slot, (write, None)));
        dot.install = Some(write);
        if let Some(prev) = self.view.replacement(write) {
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
        let continuation = matches!(from,Port::Function(i) if self.view.continues(i));
        let signs = [from, to]
            .into_iter()
            .filter(|port| !continuation || *port!=from)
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
            continuation,
            word,
        });
        self.body.moments.push(Moment {
            row,
            dots,
            arrow,
            signs,
        });
    }

    fn access(&self, s: Slot, at: (Id, Option<Id>)) -> Brush {
        let point = at.1.map_or((at.0, usize::MAX), |r| {
            self.h.shared.ends[self.releases[r]].at(&self.h.turns)
        });
        let mut brush = held(self.f, s);
        for (&issue, loan) in self.h.shared.loans.range(..=point.0) {
            if loan.owner != s || (issue, usize::MAX) > point {
                continue;
            }
            let end = self.releases.iter().enumerate().find_map(|(rank, &id)| {
                let e = &self.h.shared.ends[id];
                (e.issue == issue).then(|| (e.at(&self.h.turns), Some(rank)))
            });
            if end.is_some_and(|stop| (point, at.1) >= stop) {
                continue;
            }
            let Borrow { access, .. } = self.h.events[issue].action else {
                unreachable!()
            };
            if self.h.shared.at_cut(access, issue, point.0).kind == BorrowKind::Mutable {
                return Brush::Missing;
            }
            brush = Brush::Double;
        }
        brush
    }

    // Attach an already authorized payment. The incoming
    // argument and the final input can be different arrows.
    fn join_return(
        &mut self,
        id: Id,
        owner: Slot,
        after: Brush,
        still: Option<Remaining>,
        issue: Id,
        final_input: Id,
    ) {
        let moments = &mut self.body.moments;
        let find = |id| {
            moments
                .iter()
                .rposition(|m| {
                    m.arrow.as_ref().is_some_and(
                        |a| matches!(a.word.fact, Fact::Event(k) | Fact::Direct(k,_) if k == id),
                    )
                })
                .expect("input at a scheduled return")
        };
        let first = find(issue);
        let last = find(final_input);
        moments[last]
            .arrow
            .as_mut()
            .unwrap()
            .returns
            .push((owner, id));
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
    }

    fn release(&mut self, rank: usize, id: Id, end: &history::LoanEnd) {
        let issue = end.issue;
        let owner = self.h.shared.loans[&issue].owner;
        let point = end.at(&self.h.turns);
        let after = self.access(owner, (point.0, Some(rank)));
        let still = self.view.remaining(id);
        if let Some((issue, last)) = self.view.direct(id) {
            self.join_return(id, owner, after, still, issue, last);
            return;
        }
        let label = self.body.columns[owner].label.clone();
        let Borrow { source, access, .. } = self.h.events[issue].action else {
            unreachable!()
        };
        let access = self.h.shared.at_cut(access, issue, point.0);
        let release = |why| Claim::Release {
            arguments: self.view.arguments(id),
            access,
            owner: label,
            still,
            issued: if matches!(why, EndCause::Reassigned(None)) {
                vec![source.token.first]
            } else {
                vec![]
            },
            why,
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
            let (next, write) = self
                .view
                .next(self.file, id, departed.iter().map(|r| r.slot));
            let claim = release(EndCause::Last {
                next,
                names,
                line: None,
                here: self
                    .view
                    .qualifier(id, end.row(self.h), departed.iter().map(|r| r.slot)),
            });
            let mut word = Word::new(Fact::Release(id), claim, token).also(source.token);
            for r in departed {
                word = word.also(self.f.bindings[r.slot].token);
                for &site in &r.uses {
                    word = word.also(site);
                }
            }
            word = write.into_iter().fold(word, Word::also);
            if !self.view.sending(id) {
                let dot = self.named(owner, word, after);
                self.body
                    .moments
                    .push(Moment::dots(end.row(self.h), vec![dot]));
                return;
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
            Holder::Named { slot, .. }
            | Holder::Lifetime {
                slot,
                argument: None,
                ..
            } => self.view.next(self.file, id, std::iter::once(slot)),
            _ => (crate::steps::words::NextValue::None, vec![]),
        };
        let end = end.last().unwrap();
        let witness = demand(self.f, self.h, end.after);
        let last = |s: Slot| EndCause::Last {
            next,
            here: self.view.qualifier(id, witness.end, std::iter::once(s)),
            names: vec![self.body.columns[s].label.clone()],
            line: Some(witness.end),
        };
        let (from, claim) = match end.by {
            Holder::Result | Holder::Storage { .. } => unreachable!("no local release"),
            Holder::Element { call } => (
                Port::Function(call),
                release(if !self.view.sending(id) {
                    EndCause::Lifetime
                } else if self.reads_reference(call) {
                    EndCause::AfterReading
                } else {
                    EndCause::AfterCopy
                }),
            ),
            Holder::Replaced { slot, .. } | Holder::Parameter { slot } => {
                // Attribute the historical borrow to the name which
                // received it directly. A self-reborrow can be cut by
                // the very write supplying the new value.
                let mut receiver = None;
                let why = if matches!(end.by, Holder::Replaced { .. }) {
                    receiver =
                        self.h.events[issue + 1..end.after]
                            .iter()
                            .find_map(|e| match e.action {
                                Write {
                                    target,
                                    input: Input::From(k),
                                    ..
                                } if k == issue && target.slot != owner => Some(target),
                                _ => None,
                            });
                    EndCause::Reassigned(receiver.map(|p| self.f.bindings[p.slot].label.clone()))
                } else {
                    EndCause::Lifetime
                };
                let mut word = witness
                    .release(self.file, id, release(why), source.token)
                    .also(self.f.bindings[slot].token);
                if let Some(target) = receiver {
                    word = word.also(target.token);
                }
                let dot = self.named(owner, word, after);
                self.body
                    .moments
                    .push(Moment::dots(self.h.events[end.after].row, vec![dot]));
                return;
            }
            Holder::Tested { call } => (Port::Function(call), release(EndCause::Lifetime)),
            Holder::Contribution { build, .. } => {
                let construction::Mount::Number(n) = self.builds[&build] else {
                    unreachable!()
                };
                (Port::Build(build, n), release(EndCause::Assembly(n)))
            }
            Holder::Lifetime {
                slot,
                argument: input,
                ..
            } => {
                let why = input.map_or_else(
                    || last(slot),
                    |(_, call)| EndCause::Call(self.body.calls[&call].0.clone()),
                );
                let mut word = witness
                    .release(self.file, id, release(why), source.token)
                    .also(self.f.bindings[slot].token);
                if let Some((operand, _)) = input {
                    word = word.also(argument(self.h, operand));
                } else {
                    word = write.into_iter().fold(word, Word::also);
                }
                let dot = self.named(owner, word, after);
                self.body
                    .moments
                    .push(Moment::dots(self.h.events[end.after].row, vec![dot]));
                return;
            }
            Holder::Named { slot: s, .. } => (Port::Column(s), release(last(s))),
            Holder::Argument { call, .. } => (
                Port::Function(call),
                release(if self.view.discarded_result(id) {
                    EndCause::Unused(self.body.calls[&call].0.clone())
                } else {
                    EndCause::Call(self.body.calls[&call].0.clone())
                }),
            ),
        };
        let mut word = witness.release(self.file, id, claim, source.token);
        word = write.into_iter().fold(word, Word::also);
        if let Holder::Argument { call, .. } = end.by {
            let shared = &self.h.shared;
            let mut operands = std::collections::BTreeSet::new();
            for (&arg, w) in &shared.arguments {
                if w.call == call && shared.kept(w).any(|k| k == issue) {
                    operands.insert(arg);
                }
            }
            // A position of a container can require the lifetime
            // without supplying the address (the receiver of push).
            if operands.is_empty() {
                for (&arg, held) in &shared.enclosed {
                    if matches!(held.by, Holder::Argument{call:c,..} if c==call)
                        && held.issues.contains(&issue)
                    {
                        operands.insert(arg);
                    }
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
            // Some direct loans need only the owner dot.
            Holder::Argument { .. } | Holder::Element { .. } if !self.view.sending(id) => {
                self.body.moments.push(Moment::dots(row, dots));
                return;
            }
            Holder::Tested { .. } => {
                self.body.moments.push(Moment::dots(row, dots));
                return;
            }
            _ => {}
        }
        self.transfer(row, from, Port::Column(owner), false, word, dots);
    }

    fn provides(&self, at: Site, ty: &Kind, call: Option<&str>) -> Claim {
        // A delayed move can be outside the choice. The written
        // supplier still belongs to the innermost selected body.
        let label = self
            .h
            .turns
            .iter()
            .rev()
            .find_map(|turn| {
                let arm = &turn.fork.arms[turn.arm];
                let body = arm.body?;
                (body.start <= at.start && at.end <= body.end).then_some(arm.label)
            })
            .expect("supplier outside the choice");
        let branch = match label {
            history::Label::Then | history::Label::Let { .. } => BranchName::IfBlock,
            history::Label::Else => BranchName::ElseBranch,
            history::Label::Case { .. } => BranchName::MatchArm,
            history::Label::Skip | history::Label::Right(_) => {
                unreachable!("a logical test has no selected arm value")
            }
        };
        Claim::Provides {
            branch,
            ty: ty.clone(),
            call: call.map(str::to_owned),
        }
    }

    fn supply(&mut self, id: Id, from: Port, token: Site, ty: &Kind) {
        let receiver = self.to[id];
        let row = self.view.mark_row(self.file, id);
        let moved = self.h.moves(id, ty);
        if let (Port::Column(s), Destination::Store(_, p)) = (from, receiver) {
            if self.view.separate(id) {
                let claim = Claim::ForAssignment(self.f.bindings[s].label.clone(), moved);
                let word = Word::new(Fact::Event(id), claim, token).also(p.token);
                let brush = if moved {
                    Brush::Missing
                } else {
                    self.access(s, (id, None))
                };
                self.body
                    .moments
                    .push(Moment::dots(row, vec![self.named(s, word, brush)]));
                return;
            }
        }
        if matches!(receiver, Destination::Calculation) {
            let Port::Column(s) = from else {
                unreachable!()
            };
            let word = Word::new(
                Fact::Event(id),
                Claim::Read(self.f.bindings[s].label.clone()),
                token,
            );
            let dot = self.named(s, word, self.access(s, (id, None)));
            self.body.moments.push(Moment::dots(row, vec![dot]));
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
                    } else if let Some((i, args, range)) = index {
                        if matches!(
                            self.h.events[id].action,
                            Read {
                                mode: Mode::Share,
                                ..
                            }
                        ) {
                            if self.copies_element(i) {
                                Claim::IndexRead(name)
                            } else {
                                Claim::IndexThrough {
                                    name,
                                    index: self.body.calls[&i].0.clone(),
                                }
                            }
                        } else if let Some(bounds) = range {
                            let end = matches!(bounds, SliceRange::To)
                                || bounds == SliceRange::Between
                                    && args.last() == Some(&Input::From(id));
                            Claim::Bound {
                                name,
                                end,
                                index: self.body.calls[&i].0.clone(),
                            }
                        } else if self.copies_element(i) {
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
                    self.provides(token, ty, None)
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
                    ..
                },
            ) => (*k, id, *target),
            _ => return None,
        };
        let dest = &self.f.bindings[p.slot];
        if !self.view.leaves_block(k) {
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
                through_return: h.shared.returned.contains(&k),
                source: self.f.bindings[source.slot].label.clone(),
                name,
                loan,
            }
        } else {
            Claim::FromBlock {
                name,
                line: source.token.first,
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

    fn events(&mut self) {
        let f = self.f;
        let h = self.h;
        for item in self.view.items() {
            let id = match item {
                branch::Item::Event(k) => k,
                branch::Item::Constant { build, field } => {
                    self.contribute(build, field, None);
                    continue;
                }
                branch::Item::Release { rank, id } => {
                    self.release(rank, id, &h.shared.ends[id]);
                    continue;
                }
                branch::Item::Close(k) => {
                    let end = &h.closes[k];
                    let mut dots = vec![];
                    for &slot in &end.slots {
                        let reason = match h.exit[slot] {
                            State::Moved(k) => Exit::Moved(argument(h, k).first),
                            _ if self.view.exit(slot).is_some() => Exit::Dropped,
                            _ => Exit::Plain,
                        };
                        let claim = Claim::Leaves(
                            f.bindings[slot].label.clone(),
                            f.bindings[slot].ty.clone(),
                            reason,
                        );
                        dots.push(Dot {
                            separate: false,
                            slot,
                            install: None,
                            paid: None,
                            witnesses: Vec::new(),
                            through: false,
                            words: std::iter::once(Word::new(
                                Fact::End(slot),
                                claim,
                                last_byte(end.block),
                            ))
                            .chain(self.view.storage(f, slot))
                            .collect(),
                            drop: self.view.exit(slot),
                            after: None,
                        });
                    }
                    self.body.moments.push(Moment::dots(end.block.last, dots));
                    continue;
                }
            };
            let e = &h.events[id];
            if let Destination::Field(build, field) = self.to[id] {
                self.contribute(build, field, Some(id));
                continue;
            }
            let row = self.view.mark_row(self.file, id);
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
                Complete { call } => {
                    let (name, path) = &self.body.calls[call];
                    if self.view.start_sign(id) {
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
                            if access.kind == BorrowKind::Reserved && !h.private_temporary(value) {
                                let Destination::Temporary { slot, .. } = self.to[value] else {
                                    unreachable!()
                                };
                                let (name, path) = &self.body.calls[call];
                                let claim = Claim::Release {
                                    issued: vec![],
                                    arguments: None,
                                    access,
                                    still: None,
                                    why: EndCause::Call(name.clone()),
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
                Lend { value, .. } | EndTemporary { value, .. } if h.private_temporary(*value) => {
                    continue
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
                        argument: None,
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
                        let word =
                            Word::new(fact, Claim::ReturnBorrow(name, *access), source.token);
                        let after = self.access(source.slot, (id, None));
                        let dot = self.named(source.slot, word.clone(), after);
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
                    if let Destination::Argument(call) | Destination::ChosenArgument(call) =
                        self.to[id]
                    {
                        let word = self.sent(id, *source, call);
                        let after = self.access(source.slot, (id, None));
                        let dot = self.named(source.slot, word.clone(), after);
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
                    let separate = self.view.separate(id);
                    let owner = f.bindings[source.slot].label.clone();
                    let claim = if separate {
                        Claim::BorrowForAssignment(owner, *access, h.shared.returned.contains(&id))
                    } else {
                        Claim::Borrow {
                            through_return: h.shared.returned.contains(&id),
                            slice: h.shared.slices.contains(&id),
                            access: *access,
                            weakened: access.kind == BorrowKind::Mutable
                                && !f.bindings[p.slot].ty.is_mutable_reference(),
                            name: f.bindings[p.slot].label.clone(),
                            owner,
                        }
                    };
                    let word = Word::new(fact, claim, source.token).also(p.token);
                    // As for any self-transfer, the outgoing
                    // arrow and the one receiving dot have
                    // different jobs even in a single column.
                    let mut dots = vec![];
                    if separate || p.slot != source.slot {
                        dots.push(self.named(
                            source.slot,
                            word.clone(),
                            self.access(source.slot, (id, None)),
                        ));
                    }
                    if separate {
                        self.body.moments.push(Moment::dots(row, dots));
                        continue;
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
                Store { target, input, .. } | Write { target, input, .. } if matches!(input, Input::From(k) if self.view.separate(*k)) => {
                    self.receive_saved(id, *target, input)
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
                    ..
                } if matches!(h.events[*k].action, Call { .. }) => {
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
                    self.supply(id, Port::Function(id), *path, result);
                    continue;
                }
                Build { .. } => {
                    self.finish_build(id);
                    continue;
                }
                Save { .. } if matches!(self.to[id], Destination::Calculation) => continue,
                Save { result, .. } if matches!(self.to[id], Destination::Argument(_)) => {
                    let Destination::Argument(call) = self.to[id] else {
                        unreachable!()
                    };
                    let (name, path) = &self.body.calls[&call];
                    let origin = e.arm_value.expect("argument in selected arm");
                    let word = Word::new(fact, self.provides(origin, result, Some(name)), origin)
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
                    let branch::ResultSlot { slot, token, .. } =
                        self.view.names().places[&choice.bounds()];
                    let origin = e.arm_value.expect("selected supplier");
                    let word =
                        Word::new(fact, self.provides(origin, result, None), origin).also(token);
                    self.named(slot, word, Brush::Waiting)
                }
                Write {
                    target,
                    input: Input::From(k),
                    ..
                }
                | Store {
                    target,
                    input: Input::From(k),
                    ..
                } => {
                    let Save {
                        choice, ref result, ..
                    } = h.events[*k].action
                    else {
                        unreachable!("installation without a choice")
                    };
                    let r = self.view.names().places[&choice.bounds()];
                    let s = r.slot;
                    let moved = result.moves();
                    let word = if matches!(e.action, Store { .. }) {
                        let claim = Claim::IndirectWrite(
                            self.pointed(id, target.slot),
                            result.clone(),
                            WriteFrom::Choice(r.keyword),
                        );
                        self.link_owner(id, Word::new(fact, claim, target.token).also(r.token))
                    } else {
                        Word::new(
                            fact,
                            Claim::Install {
                                name: f.bindings[target.slot].label.clone(),
                                keyword: r.keyword,
                                moved,
                            },
                            target.token,
                        )
                        .also(r.token)
                    };
                    let enter = self.receipt(id, *target, word.clone());
                    if s == target.slot {
                        self.body.moments.push(Moment::dots(row, vec![enter]));
                        continue;
                    }
                    let leave = Dot {
                        slot: s,
                        install: None,
                        separate: false,
                        paid: None,
                        witnesses: Vec::new(),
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
                    rhs,
                } => {
                    let var = &f.bindings[target.slot];
                    let constant = var.ty.is_reference() && var.ty != Kind::STR;
                    let word = Word::new(
                        fact,
                        if constant {
                            Claim::ConstantReference(var.label.clone())
                        } else {
                            Claim::Assigned(var.label.clone(), var.ty.clone())
                        },
                        e.arm_value
                            .unwrap_or(if constant { *rhs } else { target.token }),
                    )
                    .also(target.token);
                    self.receipt(id, *target, word)
                }
                Drop {
                    value,
                    cause: Cause::Test { turn, completed },
                } => {
                    let t = &h.turns[*turn];
                    let p = self.view.names().tested[&t.fork.extent.bounds()];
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
                        paid: None,
                        witnesses: Vec::new(),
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
                        slot - f.bindings.len() - self.view.names().columns.len() + 1,
                    );
                    let (token, dropped) = match e.action {
                        EndTemporary { end, dropped, .. } => {
                            let (start, _) =
                                self.file.text[..end].char_indices().next_back().unwrap();
                            (self.file.range(start, end).unwrap(), dropped)
                        }
                        _ => (last_byte(statement), true),
                    };
                    let col = &mut self.body.columns[slot];
                    col.inside.initial = Some(Word::new(
                        Fact::Between(slot, id),
                        Claim::Between(col.label.clone(), Stretch::Temporary(token.last)),
                        token,
                    ));
                    Dot {
                        slot,
                        install: None,
                        separate: matches!(e.action, EndTemporary { .. }),
                        paid: None,
                        witnesses: Vec::new(),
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
                Inspect { .. }
                | PrepareList { .. }
                | InspectResult { .. }
                | Retire { .. }
                | Unused { .. }
                | Compute { .. }
                | Save { .. }
                | Return { .. }
                | Drop { .. }
                | DropThrough { .. } => unreachable!("no mark prescribed for this instruction"),
            };
            self.body.moments.push(Moment::dots(row, vec![dot]));
        }
    }
}
