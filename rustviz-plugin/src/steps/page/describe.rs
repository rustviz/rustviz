//! Give each transfer its destination and each drop its own place on
//! a dot. This pass has no coordinates or compiler queries.
mod bends;
pub(super) mod construction;
mod indirect;
pub(super) mod loss;
mod results;
pub(super) use results::result_inputs;
mod parts;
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

// One anonymous hop can stand between the place borrowed by
// the test and its first mutable name.
pub(super) fn by_address(f: &Function, h: &History, receipt: Id, issue: Id) -> bool {
    let Origin::Issue(id) = h.shared.references[&receipt].origin else {
        return false;
    };
    let loan = &h.shared.loans[&id];
    id == issue
        || (f.test_address(loan.owner)
            && h.shared.references[&loan.receipt].origin == Origin::Issue(issue))
}

pub(super) fn narrower(h: &History, issue: Id, by: Holder) -> bool {
    let (receipt, extra) = match by {
        Holder::Named { receipt, .. } => (receipt, 0),
        Holder::Argument { operand, .. } if operand != issue => match h.events[operand].action {
            Read {
                receipt, ref field, ..
            } => (receipt, field.as_ref().map_or(0, |s| s.path.len())),
            Borrow { receipt, .. } => (receipt, 0),
            Call { .. } => return true,
            _ => unreachable!(),
        },
        _ => return false,
    };
    let loan = &h.shared.loans[&issue];
    let depth = |k| h.shared.targets.get(&k).map_or(0, |o| o.path.len());
    let Borrow { ref field, .. } = h.events[issue].action else {
        unreachable!()
    };
    depth(receipt) + extra > depth(loan.receipt) + field.as_ref().map_or(0, |s| s.path.len())
}

pub(super) fn loan_name(f: &Function, h: &History, issue: Id) -> String {
    let Borrow {
        source,
        access,
        ref field,
        ..
    } = h.events[issue].action
    else {
        unreachable!("missing borrowed place")
    };
    let root = &f.bindings[source.slot].label;
    match field {
        Some(s) => crate::steps::words::part(&root, &s.spelling),
        None => access.target(root),
    }
}

pub(super) fn result_owners(f: &Function, h: &History, call: Id) -> Vec<String> {
    let mut owners = vec![];
    for k in &h.shared.results[&call] {
        let label = loan_name(f, h, *k);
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

// A signature requires places. Cite both the base and the
// selector even on the inputs without a conflicting access.
pub(super) fn input_sites(h: &History, id: Id) -> impl Iterator<Item = Site> {
    let Borrow {
        source, ref field, ..
    } = h.events[id].action
    else {
        unreachable!("required input")
    };
    std::iter::once(source.token).chain(field.as_ref().map(|s| s.token))
}

fn argument(h: &History, operand: Id) -> Site {
    match h.events[operand].action {
        Read { source, .. } | Borrow { source, .. } | Load { source, .. } => source.token,
        Call { path, .. } => path,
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

    fn release(
        &self,
        file: &File,
        id: Id,
        claim: Claim,
        issue: Place,
        field: Option<&history::Selection>,
    ) -> Word {
        let mut word = Word::new(Fact::Release(id), claim, self.site).also(issue.token);
        if let Some(name) = issue.receiver.or_else(|| field.map(|f| f.token)) {
            word = word.also(name);
        }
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
        } => source.date(),
        Write { target, .. } | Store { target, .. } => target.token,
        Inspect { slot, .. } => f.bindings[slot].token,
        Retire { slot } => f.bindings[slot].last,
        Complete { call } => {
            let Call { path, .. } = h.events[call].action else {
                unreachable!()
            };
            path
        }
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
    // a prefix, so visit each receipt only once, in history order.
    fn suppliers(&self, demands: &[history::Demand], links: &mut Vec<Site>) {
        let events = &self.h.events;
        let mut names = std::collections::BTreeSet::new();
        for d in demands {
            if !matches!(events[d.issue].action, Borrow { access, .. } if access.kind == BorrowKind::Shared)
            {
                continue;
            }
            let mut receipt = match d.by {
                Holder::Lifetime { .. } | Holder::Parameter { .. } => continue,
                Holder::Element { .. } | Holder::Storage { .. } | Holder::Replaced { .. } => {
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

    fn invalid(
        &self,
        answer: &history::Answer,
        name: String,
        hidden: Option<(String, String)>,
        links: &mut Vec<Site>,
    ) -> Line {
        let (f, h) = (self.f, self.h);
        let State::Full(receipt) = answer.state else {
            unreachable!("no receipt for a loss")
        };
        let loss = &self.losses[&receipt];
        let owner = &f.bindings[loss.source.slot];

        let reference = &h.shared.references[&receipt];
        // The operation that blocks this use can name an
        // intermediate pointer. Only a conflict on a required
        // input needs the call's signature to explain the loss.
        let k = reference.obstacle().expect("lost public loan");
        let origin = supplier(self.h, reference.origin);
        let via = match origin {
            Origin::Result(id) if h.shared.results[&id].contains(&k) => {
                let call = self.via(origin, links).expect("result supplier");
                for &other in &h.shared.results[&id] {
                    if other != k {
                        links.extend(input_sites(h, other));
                    }
                }
                Some(crate::steps::words::WouldKeep {
                    signature: (!self.file.snippet(self.body.calls[&id].1).starts_with('['))
                        .then_some(call),
                    owners: result_owners(self.f, self.h, id),
                    alternatives: vec![],
                })
            }
            _ => None,
        };
        links.extend(loss.links(f));
        Line::Invalid {
            via,
            through: loss.through,
            name,
            owner: owner.label.clone(),
            cause: loss.cause.clone(),
            line: loss.line,
            hidden,
        }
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
        // The short wording names just one subject. A formatter
        // can borrow r itself while s keeps *r borrowed.
        let mut subjects = answer.demands.iter().map(|d| {
            let Borrow { access, .. } = h.events[d.issue].action else {
                unreachable!()
            };
            (h.shared.loans[&d.issue].field, access.through)
        });
        let mut first = None;
        let separate = subjects
            .any(|(field, through)| field.is_some() || *first.get_or_insert(through) != through);
        let line = if matches!(answer.state, State::Partial(_))
            || separate
            || (!h.turns.is_empty()
                && !answer.demands.is_empty()
                && body.groups.families.contains_key(&slot))
        {
            self.record(
                history::Subject::root(slot),
                name,
                answer,
                hidden,
                &mut links,
            )
        } else if answer.invalid.is_some() {
            self.invalid(answer, name, hidden, &mut links)
        } else if !answer.demands.is_empty() {
            // The need and the dates come from the same table
            // used for the common sentence. Link each local demand
            // here, before combining any recipient's evidence.
            let (restrictions, several, end) = self.view.needs(f, gap_id, slot);
            for d in &answer.demands {
                match d.by {
                    Holder::Element { .. } | Holder::Storage { .. } | Holder::Replaced { .. } => {
                        unreachable!("end is not a keeper")
                    }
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
                        let origin = h.shared.references[&receipt].origin;
                        let from = if access.through {
                            origin
                        } else {
                            supplier(h, origin)
                        };
                        self.via(from, &mut links);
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
            let last = &h.shared.ends[end];
            let date = match last.requirement() {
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
            };
            self.suppliers(&answer.demands, &mut links);
            Line::Borrowed {
                restrictions,
                owner: name,
                several,
                until: vec![date],
                hidden,
            }
        } else if let Some((spelling, by)) = hidden {
            let value = match answer.state {
                State::Partial(_) => unreachable!("separate explanation of the parts"),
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
                    let target = if let Some((part, named, steps)) = self.view.projection(receipt) {
                        links.extend_from_slice(steps);
                        let owner = &f.bindings[h.shared.targets[&receipt].root];
                        if named {
                            let name = crate::steps::words::part(&owner.label, part);
                            if var.ty == Kind::STR {
                                Referent::LocalSlice(name)
                            } else {
                                Referent::Local(name)
                            }
                        } else {
                            let (Kind::Shared(base) | Kind::Mutable(base)) = &var.ty else {
                                unreachable!()
                            };
                            Referent::External(base.clone(), owner.label.clone())
                        }
                    } else {
                        match supplier(self.h, direct) {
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
                        }
                    };
                    if var.ty.is_mutable_reference() {
                        Line::MutableReference(name, target)
                    } else {
                        Line::Reference(name, target)
                    }
                }
                State::Partial(_) => unreachable!("separate explanation of the parts"),
                State::Full(_) => Line::Full(name, var.ty.clone()),
                State::Empty => Line::Empty(name),
                State::Moved(id) => Line::Lost {
                    name,
                    line: h.events[id].row,
                },
            }
        };
        let claim = Claim::AtBreak(line, self.view.rights(gap_id, slot));
        let mut word = Word::new(Fact::Gap(gap_id, slot), claim, var.token);
        // Conflict evidence is positional. A name in a pattern
        // can be both the question and the selector of its loan.
        if matches!(word.claim, Claim::AtBreak(Line::Invalid { .. }, _)) {
            word.pieces.extend(links);
            word
        } else {
            links.into_iter().fold(word, Word::also)
        }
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
    let mutable = |s: Slot| {
        f.bindings.get(s).is_some_and(|b| {
            b.mutable || (view.groups().families.contains_key(&s) && b.fields_mutable())
        })
    };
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
            Borrow { source, .. } if mutable(source.slot) => {
                rows[source.slot].push((source.date().first, e.row));
            }
            WriteField { target, .. } => {
                if !full[target.slot] {
                    rows[target.slot].push((e.row, finish(target.token)));
                }
                full[target.slot] =
                    h.parts.remaining[&id].len() == f.bindings[target.slot].members.len();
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
            Borrow { access, .. } if access.kind == BorrowKind::Mutable);
        if exclusive || mutable(owner) {
            rows[owner].push((h.events[last.after].row, finish(token)));
        }
    }
    for (&receipt, loss) in losses {
        let slot = h.shared.references[&receipt].slot;
        match (loss.dot, &loss.cause) {
            (Fact::Event(k), Change::Assignment(_) | Change::Update(_)) => {
                rows[slot].push((h.events[k].row, finish(loss.site)));
            }
            // A formatting argument can be borrowed before the
            // invocation's last row.
            (Fact::Event(k), Change::SharedBorrow(_) | Change::Formatting(_)) => {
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
        groups: view.groups().clone(),
        columns: vec![],
        bends: BTreeMap::new(),
        omitted: view.omitted().clone(),
        tokens: vec![],
        prefixes: h
            .events
            .iter()
            .filter_map(|e| {
                let (_, s) = e.action.occurrence()?;
                (!s.prefix.is_empty()).then(|| ((s.token.start, s.token.end), s.prefix.clone()))
            })
            .collect(),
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
        stops[h.shared.references[&id].slot].insert(id, loss.dot);
    }
    // A loss covered by a new receipt at the same stop
    // cannot cut a stroke belonging to the new occupant.
    for id in view.covered() {
        let slot = h.shared.references[&id].slot;
        assert!(stops[slot].remove(&id).is_some());
    }
    for (slot, var) in f.bindings.iter().enumerate() {
        let label = var.label.clone();
        let mut heading = if view.omitted().contains(&slot) {
            vec![]
        } else {
            vec![Word::new(
                Fact::Heading(slot),
                if var.result_subject() {
                    Claim::SubjectHeading(label.clone(), var.ty.clone())
                } else {
                    Claim::Heading(label.clone(), var.ty.clone())
                },
                var.token,
            )]
        };
        if !var.mutable && var.subject.is_none() {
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
            var.subject.is_none()
                && v.name == var.name
                && v.declared.end <= var.declared.start
                && var.declared.start < v.scope.end
        }) {
            let before = &f.bindings[old];
            // A braced body and its pattern frame can end on the
            // same token, with no intervening use of the older name.
            let restore = (var.scope.end < before.scope.end).then_some(var.scope);
            b.columns[old].spelling = Some(Box::new(Word::new(
                Fact::Spelling(old),
                Claim::OtherBinding(before.spelling.clone()),
                before.token,
            )));
            b.columns[old]
                .hidden
                .push((var.declared, restore, view.declared_on(slot)));
        }
        let scope = (var.subject.is_none()
            && slot >= f.parameters
            && var.declared.first < var.declared.last)
            .then(|| {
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

    b.field_headings(f);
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
    for (i, (_, kind)) in f
        .discards
        .iter()
        .filter(|(_, t)| t.needs_drop())
        .enumerate()
    {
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
                if !capture && source.slot < f.bindings.len() {
                    b.tokens.push((source.token, Port::Column(source.slot)));
                    if let Some((p, field)) =
                        e.action.selection().filter(|(p, _)| p.receiver.is_none())
                    {
                        let s = b.groups.column(p.subject(Some(field)));
                        b.tokens
                            .extend(field.tokens().map(|token| (token, Port::Column(s))));
                    }
                }
            }
            Call { path: site, .. } => b.tokens.push((*site, Port::Function(id))),
            Write { target, .. } | WriteField { target, .. } | Store { target, .. }
                if target.token != f.bindings[target.slot].token =>
            {
                b.tokens.push((target.token, Port::Column(target.slot)));
                if let Some(s) = e.action.destination_field() {
                    let col = b.groups.column(target.subject(Some(s)));
                    b.tokens
                        .extend(s.tokens().map(|token| (token, Port::Column(col))));
                }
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
            book.field_intervals(i, slot, gap, answer);
            let word = book.explanation(i, slot, answer);
            let brush = book.brush(answer);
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
    book.remainders();
    book.field_labels();
    book.bends();
    book.body
}

impl Book<'_> {
    fn named(&self, slot: Slot, word: Word, after: Brush) -> Dot {
        Dot {
            slot,
            install: None,
            paid: None,
            witnesses: Vec::new(),
            label: None,
            own_track: false,
            through: false,
            words: vec![word],
            drop: None,
            after: Some(after),
        }
    }

    fn receiving(&self, id: Id, p: Place) -> (Slot, String, Kind) {
        let field = self.h.events[id].action.destination_field();
        let col = self.body.groups.column(p.subject(field));
        let ty = field.map_or_else(|| self.f.bindings[p.slot].ty.clone(), |s| s.ty.clone());
        (col, self.operand_name(id, p.slot), ty)
    }

    fn destination(&self, receiver: Destination) -> (Port, To, Option<Site>) {
        match receiver {
            Destination::Store(id, p) => {
                let (col, label, _) = self.receiving(id, p);
                (Port::Column(col), To::Named(label), Some(p.token))
            }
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
            let mut dot = self.starred(write, self.receiving(write, target).0, word);
            dot.install = Some(write);
            dot.drop = self.view.replacement(write);
            return dot;
        }
        // A write can itself discharge loans through the old
        // pointer. Keep their ink to the payment on this very
        // operation, just as for an end on a call.
        let (col, label, ty) = self.receiving(write, target);
        let mut dot = self.named(col, word, self.access(col, (write, None)));
        dot.install = Some(write);
        if let Some(prev) = self.view.replacement(write) {
            // The construction arrow already names both the old
            // drop and the incoming result, in that public order.
            if !matches!(
                dot.words[0].claim,
                Claim::Finish {
                    to: crate::steps::words::Delivery::Replace(_)
                        | crate::steps::words::Delivery::ReplaceParts(..),
                    ..
                }
            ) {
                let old = match self.old_fields(slot, prev) {
                    Some(fields) => Claim::ReplacedParts(fields),
                    None => Claim::Replaced(label, ty),
                };
                dot.words.insert(
                    0,
                    self.link_field(write, Word::new(Fact::Event(prev), old, target.token)),
                );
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
                    Port::Function(id) if self.unused.get(&id) == Some(&word.fact) => {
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
            fields: [None, None],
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
        let subject = self.body.groups.place(s);
        let mut brush = if subject.field.is_some() && self.f.bindings[subject.slot].fields_mutable()
        {
            Brush::Full
        } else {
            held(self.f, subject.slot)
        };
        for (rank, &id) in self.releases.iter().enumerate() {
            let end = &self.h.shared.ends[id];
            if self.h.shared.loans[&end.issue].place().overlaps(
                subject,
                self.f
                    .bindings
                    .get(subject.slot)
                    .map_or(&[], |b| &b.members),
            ) && (end.issue, usize::MAX) <= point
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
            *remains = still.clone();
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
        let loan = &self.h.shared.loans[&issue];
        let owner = self.body.groups.column(loan.place());
        let point = end.at(&self.h.turns);
        let after = self.access(owner, (point.0, Some(rank)));
        let still = self.view.remaining(self.f, id);
        if let Some((issue, last)) = self.view.direct(id) {
            self.join_return(id, owner, after, still, issue, last);
            return;
        }
        let label = self.operand_name(issue, owner);
        let Borrow {
            source,
            access,
            ref field,
            ..
        } = self.h.events[issue].action
        else {
            unreachable!()
        };
        let access = access.named(loan.field.is_some());
        let release = |why| Claim::Release {
            arguments: self.view.arguments(id),
            access,
            owner: label,
            still,
            issued: if matches!(why, EndCause::Reassigned(None)) {
                vec![source.date().first]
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
            let visible = departed
                .iter()
                .map(|r| r.slot)
                .filter(|&s| !self.f.test_address(s));
            let names: Vec<_> = visible
                .clone()
                .map(|s| self.f.bindings[s].label.clone())
                .collect();
            let (next, write) = self.view.next(self.file, id, visible.clone());
            let claim = release(if names.is_empty() {
                EndCause::Test
            } else {
                EndCause::Last {
                    next,
                    names,
                    line: None,
                    here: self.view.qualifier(id, end.row(self.h), visible),
                }
            });
            let mut word = Word::new(Fact::Release(id), claim, token).also(source.token);
            if let Some(part) = field.as_ref().map(|s| s.token).or(source.receiver) {
                word = word.also(part)
            }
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
        let last = |s: Slot| {
            if self.f.test_address(s) {
                EndCause::Test
            } else {
                EndCause::Last {
                    next,
                    here: self.view.qualifier(id, witness.end, std::iter::once(s)),
                    names: vec![self.body.columns[s].label.clone()],
                    line: Some(witness.end),
                }
            }
        };
        let (from, claim) = match end.by {
            Holder::Storage { .. } => unreachable!("paid at the close"),
            Holder::Element { call } => (Port::Function(call), release(EndCause::AfterCopy)),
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
                    EndCause::Reassigned(
                        receiver
                            .filter(|p| !self.f.test_address(p.slot))
                            .map(|p| self.f.bindings[p.slot].label.clone()),
                    )
                } else {
                    EndCause::Lifetime
                };
                let mut word = witness
                    .release(self.file, id, release(why), source, field.as_ref())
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
                    .release(self.file, id, release(why), source, field.as_ref())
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
        let mut word = witness.release(self.file, id, claim, source, field.as_ref());
        word = write.into_iter().fold(word, Word::also);
        if let Holder::Argument { call, .. } = end.by {
            for (&arg, w) in &self.h.shared.arguments {
                if w.call == call && self.h.shared.kept(w).any(|k| k == issue) {
                    word = word.also(argument(self.h, arg));
                }
            }
        }
        let mut dots = vec![self.named(owner, word.clone(), after)];
        let row = self.h.events[end.after].row;
        if !self.view.sending(id) {
            self.body.moments.push(Moment::dots(row, dots));
            return;
        }
        if let Holder::Named { slot: s, .. } = end.by {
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
            dots.push(self.named(s, word.clone(), brush));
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
            history::Label::Skip => unreachable!("a skipped block has no value"),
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
        let moved = ty.moves()
            && !matches!(
                self.h.events[id].action,
                Read {
                    mode: Mode::Share,
                    ..
                }
            );
        if let (Port::Column(s), Destination::Store(w, p)) = (from, receiver) {
            if self.view.separate(id) {
                let claim = Claim::ForAssignment(self.operand_name(id, s), moved);
                let word = self.link_field(
                    w,
                    self.link_field(id, Word::new(Fact::Event(id), claim, token))
                        .also(p.token),
                );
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
                Claim::Read(self.operand_name(id, s)),
                token,
            );
            let dot = self.named(s, self.link_field(id, word), self.access(s, (id, None)));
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
                    let name = self.operand_name(id, slot);
                    let (claim, after) = if matches!(receiver, Destination::Test) {
                        (Claim::Test(name), self.access(slot, (id, None)))
                    } else if moved {
                        (Claim::UnusedMove(name), Brush::Missing)
                    } else {
                        (Claim::UnusedCopy(name), self.access(slot, (id, None)))
                    };
                    let dot = self.named(
                        slot,
                        self.link_field(id, Word::new(Fact::Event(id), claim, token)),
                        after,
                    );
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
            mode: Mode::Share,
            field: Some(field),
            ..
        } = &self.h.events[id].action
        {
            Word::new(
                Fact::Event(id),
                Claim::FieldBorrow {
                    place: crate::steps::words::part(
                        &self.body.columns[source.slot].label,
                        &field.spelling,
                    ),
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
                (Some((w, _)), _) => {
                    let src = match from {
                        Port::Column(_) if load => WriteFrom::Through(self.pointed(id)),
                        Port::Column(s) => WriteFrom::Binding(self.operand_name(id, s)),
                        Port::Function(i) => WriteFrom::Call(self.body.calls[&i].0.clone()),
                        _ => unreachable!(),
                    };
                    Claim::IndirectWrite(self.pointed(w), ty.clone(), src)
                }
                (None, Port::Column(_)) if load => {
                    Claim::IndirectRead(self.pointed(id), ReadFor::Transfer(to))
                }
                (None, Port::Column(s)) => {
                    let name = self.operand_name(id, s);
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
                            Claim::IndexThrough {
                                name,
                                index: self.body.calls[&i].0.clone(),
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
                (None, Port::Function(i)) if matches!(receiver,Destination::Store(_,p) if self.f.bindings[p.slot].result_subject()) => {
                    Claim::SubjectCall(self.body.calls[&i].0.clone(), ty.clone(), false)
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
            let mut word = self.link_field(id, Word::new(Fact::Event(id), claim, token));
            if let Some(site) = site {
                word = word.also(site);
            }
            if let Destination::Store(w, _) = receiver {
                word = self.link_field(w, word);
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
        if !self.view.leaves_block(k) {
            return None;
        }
        let dest = &self.f.bindings[p.slot];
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
        let field = h.events[k].action.selection().map(|(_, s)| s);
        let col = self.body.groups.column(source.subject(field));
        let name = dest.label.clone();
        let claim = if id == k {
            Claim::OutOfBlock {
                source: self.operand_name(k, col),
                name,
                loan: loan.map(|a| a.named(field.is_some())),
            }
        } else {
            Claim::FromBlock {
                name,
                line: source.date().first,
            }
        };
        let word = self
            .link_field(k, Word::new(Fact::Event(id), claim, source.token))
            .also(p.token)
            .also(self.file.final_token(close.block));
        Some(if id == k {
            let after = if loan.is_some() {
                self.access(col, (k, None))
            } else {
                Brush::Missing
            };
            self.named(col, word, after)
        } else {
            self.receipt(write, p, word)
        })
    }

    // Use the occurrence of the borrowed place and that of the
    // pattern name, just as for a match directly on the place.
    // The operator is a further source link, never a heading.
    fn subject_mark(&mut self, id: Id, row: usize, stage: branch::SubjectMark) {
        use branch::SubjectMark::*;
        let a = match stage {
            Test(a) | Bind(a, ..) => a,
            Produced(p) => {
                let sign = match &self.h.events[id].action {
                    Call { path, result, .. } => {
                        let word = Word::new(
                            Fact::Event(id),
                            Claim::SubjectCall(
                                self.body.calls[&id].0.clone(),
                                result.clone(),
                                true,
                            ),
                            *path,
                        )
                        .also(p.token);
                        Sign {
                            port: Port::Function(id),
                            words: vec![word],
                        }
                    }
                    Build { shape, result, .. } => {
                        let construction::Mount::Number(number) = self.builds[&id] else {
                            unreachable!()
                        };
                        let claim = Claim::Finish {
                            number,
                            ty: result.clone(),
                            to: crate::steps::words::Delivery::Inspected,
                        };
                        let word = Word::new(Fact::Event(id), claim, shape.head).also(p.token);
                        self.build_sign(Port::Build(id, number), word)
                    }
                    _ => unreachable!(),
                };
                let mut moment = Moment::dots(row, vec![]);
                moment.signs.push(sign);
                self.body.moments.push(moment);
                return;
            }
            Receive(s, write, p) => {
                let name = self.f.bindings[p.slot].label.clone();
                let owner = self.operand_name(id, s);
                let claim = match self.h.events[id].action {
                    Read {
                        mode: Mode::Move, ..
                    } => Claim::Move(owner, To::Named(name)),
                    Read {
                        mode: Mode::Copy, ..
                    } => Claim::Copy(owner, To::Named(name)),
                    Borrow { access, .. } => Claim::Borrow {
                        slice: false,
                        access,
                        name,
                        owner,
                        weakened: false,
                    },
                    _ => unreachable!(),
                };
                let word =
                    Word::new(Fact::Event(id), claim, self.f.bindings[s].token).also(p.token);
                let dot = self.receipt(write, p, word);
                self.body.moments.push(Moment::dots(row, vec![dot]));
                return;
            }
            Inspection => unreachable!(),
        };
        let place = self.operand_name(a.issue, a.column);
        let issue = &self.h.events[a.issue].action;
        let through =
            issue.selection().is_none() && self.f.bindings[a.place.slot].ty.is_reference();
        let claim = match stage {
            Test(_) => Claim::Test(if through {
                format!("What {place} points to")
            } else {
                place
            }),
            Bind(_, _, p) => {
                let name = self.f.bindings[p.slot].label.clone();
                let event = &self.h.events[id].action;
                let owner = event.selection().map_or_else(
                    || place.clone(),
                    |(_, f)| crate::steps::words::part(&place, &f.spelling),
                );
                let ty = &self.f.bindings[p.slot].ty;
                if ty.is_reference() {
                    let kind = if ty.is_mutable_reference() {
                        BorrowKind::Mutable
                    } else {
                        BorrowKind::Shared
                    };
                    Claim::Borrow {
                        slice: false,
                        access: history::Access {
                            kind,
                            through: through && event.selection().is_none(),
                        },
                        weakened: false,
                        name,
                        owner,
                    }
                } else {
                    Claim::Copy(owner, To::Named(name))
                }
            }
            Produced(_) | Receive(..) | Inspection => unreachable!(),
        };
        let mut word = Word::new(Fact::Event(id), claim, a.place.token);
        if let Bind(_, _, p) = stage {
            word = word.also(p.token)
        }
        word = self.link_field(a.issue, word).also(a.operator);
        let dot = self.named(a.column, word.clone(), self.access(a.column, (id, None)));
        if let Bind(_, write, p) = stage {
            let into = self.receipt(write, p, word.clone());
            self.transfer(
                row,
                Port::Column(a.column),
                Port::Column(p.slot),
                false,
                word,
                vec![dot, into],
            );
        } else {
            self.body.moments.push(Moment::dots(row, vec![dot]));
        }
    }

    fn events(&mut self) {
        let f = self.f;
        let h = self.h;
        for item in self.view.items() {
            let id = match item {
                branch::Item::Event(k) => k,
                branch::Item::Constant { build, field } => {
                    self.contribute(build, field);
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
                        if self.body.omitted.contains(&slot) {
                            continue;
                        }
                        let reason = match h.exit[slot] {
                            State::Moved(k) => Exit::Moved(h.events[k].row),
                            State::Partial(_) => self.partial_exit(slot, self.view.exit(slot)),
                            _ if self.view.exit(slot).is_some() => Exit::Dropped,
                            _ => Exit::Plain,
                        };
                        let claim = Claim::Leaves(
                            if f.bindings[slot].subject.is_some() {
                                "The temporary".into()
                            } else {
                                f.bindings[slot].label.clone()
                            },
                            f.bindings[slot].ty.clone(),
                            reason,
                        );
                        dots.push(Dot {
                            slot,
                            label: None,
                            own_track: false,
                            install: None,
                            paid: None,
                            witnesses: Vec::new(),
                            through: false,
                            words: std::iter::once(Word::new(
                                Fact::End(slot),
                                claim,
                                f.bindings[slot].last,
                            ))
                            .chain(self.view.storage(f, slot))
                            .collect(),
                            drop: self.view.exit(slot),
                            after: None,
                        });
                    }
                    if h.turns.is_empty() && !h.parts.remaining.is_empty() {
                        dots.sort_by_key(|d| d.drop.unwrap_or(usize::MAX));
                        for d in &mut dots {
                            d.own_track = true;
                        }
                        let count = dots.partition_point(|d| d.drop.is_some());
                        for d in dots.drain(..count) {
                            self.body
                                .moments
                                .push(Moment::dots(end.block.last, vec![d]));
                        }
                    }
                    if !dots.is_empty() {
                        self.body.moments.push(Moment::dots(end.block.last, dots));
                    }
                    continue;
                }
            };
            let e = &h.events[id];
            if let Destination::Field(build, field) = self.to[id] {
                self.contribute(build, field);
                continue;
            }
            let row = self.view.mark_row(self.file, id);
            if let Some(stage) = self.view.subject_mark(id) {
                self.subject_mark(id, row, stage);
                continue;
            }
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
                Borrow { source, field, .. }
                | Read {
                    source,
                    field: field @ Some(_),
                    mode: Mode::Share,
                    ..
                } if !matches!(e.action, Read { .. })
                    || !matches!(self.to[id], Destination::Caller) =>
                {
                    let col = self.body.groups.column(source.subject(field.as_ref()));
                    let access = match e.action {
                        Borrow { access, .. } => access.named(field.is_some()),
                        _ => history::Access::SHARED,
                    };
                    if let Destination::Caller = self.to[id] {
                        let name = self.operand_name(id, col);
                        let word = self.link_field(
                            id,
                            Word::new(fact, Claim::ReturnBorrow(name), source.token),
                        );
                        let dot = self.named(col, word.clone(), Brush::Missing);
                        self.transfer(row, Port::Column(col), Port::Caller, false, word, vec![dot]);
                        continue;
                    }
                    if let Destination::Argument(call) | Destination::ChosenArgument(call) =
                        self.to[id]
                    {
                        let word = self.sent(id, *source, call);
                        // This view leaves no local end at which to
                        // restore write access through the parameter.
                        let after = if h.shared.returned == Some(id) {
                            Brush::Double
                        } else {
                            self.access(col, (id, None))
                        };
                        let dot = self.named(col, word.clone(), after);
                        self.transfer(
                            row,
                            Port::Column(col),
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
                    let owner = self.operand_name(id, col);
                    let claim = if separate {
                        Claim::BorrowForAssignment(owner, access)
                    } else {
                        Claim::Borrow {
                            slice: h.shared.slices.contains(&id),
                            access: access,
                            weakened: access.kind == BorrowKind::Mutable
                                && !f.bindings[p.slot].ty.is_mutable_reference(),
                            name: f.bindings[p.slot].label.clone(),
                            owner,
                        }
                    };
                    let word = self
                        .link_field(id, Word::new(fact, claim, source.token))
                        .also(p.token);
                    // As for any self-transfer, the outgoing
                    // arrow and the one receiving dot have
                    // different jobs even in a single column.
                    let mut dots = vec![];
                    if separate || p.slot != col {
                        dots.push(self.named(col, word.clone(), self.access(col, (id, None))));
                    }
                    if separate {
                        self.body.moments.push(Moment::dots(row, dots));
                        continue;
                    }
                    dots.push(self.receipt(write, p, word.clone()));
                    self.transfer(
                        row,
                        Port::Column(col),
                        Port::Column(p.slot),
                        false,
                        word,
                        dots,
                    );
                    continue;
                }
                Load {
                    source,
                    result,
                    field,
                    ..
                } => {
                    if let Some(dot) = self.lone_star(id, *source) {
                        dot
                    } else {
                        let col = self.body.groups.column(source.subject(field.as_ref()));
                        self.supply(id, Port::Column(col), source.token, result);
                        continue;
                    }
                }
                Store { target, input, .. }
                | WriteField { target, input, .. }
                | Write { target, input, .. }
                    if matches!(input, Input::From(k) if self.view.separate(*k)) =>
                {
                    self.receive_saved(id, *target, input)
                }
                Store {
                    target,
                    input: input @ (Input::Constant | Input::Computed(_)),
                    ..
                } => self.store_result(id, *target, input),
                // One target token. Its implicit read is charged
                // to the operation immediately before installation.
                Read {
                    mode: Mode::Update, ..
                } => continue,
                Borrow { .. } => unreachable!(),
                Read { source, field, .. } => {
                    let col = self.body.groups.column(source.subject(field.as_ref()));
                    self.supply(
                        id,
                        Port::Column(col),
                        source.token,
                        field
                            .as_ref()
                            .map_or(&f.bindings[source.slot].ty, |f| &f.ty),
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
                | WriteField {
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
                    let (receiving, name, _) = self.receiving(id, *target);
                    let word = if matches!(e.action, Store { .. }) {
                        let claim = Claim::IndirectWrite(
                            self.pointed(id),
                            result.clone(),
                            WriteFrom::Choice(r.keyword),
                        );
                        self.link_owner(
                            id,
                            self.link_field(id, Word::new(fact, claim, target.token).also(r.token)),
                        )
                    } else {
                        self.link_field(
                            id,
                            Word::new(
                                fact,
                                Claim::Install {
                                    name,
                                    keyword: r.keyword,
                                    moved,
                                },
                                target.token,
                            )
                            .also(r.token),
                        )
                    };
                    let enter = self.receipt(id, *target, word.clone());
                    if s == receiving {
                        self.body.moments.push(Moment::dots(row, vec![enter]));
                        continue;
                    }
                    let leave = Dot {
                        label: None,
                        own_track: false,
                        slot: s,
                        install: None,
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
                        Port::Column(receiving),
                        moved,
                        word,
                        vec![leave, enter],
                    );
                    continue;
                }
                Write {
                    target,
                    input: Input::Constant | Input::Computed(_),
                    ..
                }
                | WriteField {
                    target,
                    input: Input::Constant | Input::Computed(_),
                    ..
                } => {
                    let (_, label, ty) = self.receiving(id, *target);
                    let word = self.link_field(
                        id,
                        Word::new(
                            fact,
                            Claim::Assigned(label, ty),
                            e.arm_value.unwrap_or(target.token),
                        )
                        .also(target.token),
                    );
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
                        label: None,
                        own_track: false,
                        install: None,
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
                } => {
                    let Destination::Temporary { slot, statement } = self.to[*value] else {
                        unreachable!("discard has a column")
                    };
                    let end = Claim::TemporaryEnd(
                        h.supplied(f, *value).unwrap().clone(),
                        slot - self.body.groups.named() - self.view.names().columns.len() + 1,
                    );
                    let token = last_byte(statement);
                    let col = &mut self.body.columns[slot];
                    col.inside.initial = Some(Word::new(
                        Fact::Between(slot, id),
                        Claim::Between(col.label.clone(), Stretch::Temporary(token.last)),
                        token,
                    ));
                    Dot {
                        slot,
                        install: None,
                        paid: None,
                        witnesses: Vec::new(),
                        label: None,
                        own_track: false,
                        through: false,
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
                Inspect { .. }
                | Retire { .. }
                | Complete { .. }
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
