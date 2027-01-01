//! Give each transfer its destination and each drop its own place on
//! a dot. This pass has no coordinates or compiler queries.
mod bends;
mod construction;
mod indirect;
mod parts;

use super::{model::*, *};
use crate::steps::words::{
    temporary, BorrowKind, BorrowedPlace, Change, Claim, Exit, Hidden, Line, Pointee, ReadFor,
    Readers, Referent, Restriction, SurvivingPlace, To, WriteFrom,
};
use crate::steps::written::{Form, Place};
use history::{Action::*, Cause, Holder, Input, Loss, Mode, Origin, State};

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

// Find the saved argument whose activation conflicts with an old reference.
// Its issue and end name the same call, even with several mutable arguments.
fn reservation<'a>(
    f: &Function,
    h: &'a History,
    issue: Id,
    call: Id,
) -> (usize, &'a history::LoanEnd) {
    h.shared.ends.iter().enumerate().find(|(_, end)| {
        h.shared.loans[&end.issue].place().overlaps(h.shared.loans[&issue].place(),&f.bindings[h.shared.loans[&issue].owner].members)
            && matches!(end.by, Holder::Argument{call: c,..} if c == call)
            && matches!(h.events[end.issue].action, Borrow{access,..} if access.kind == BorrowKind::Reserved)
    }).expect("a reservation has one end")
}

// A reference keeps the same supplier. Its column can nevertheless
// become unusable at a dot on a different column, even within a row.
fn invalidated(f: &Function, h: &History, slot: Slot) -> Option<Fact> {
    let reference = h.shared.references.values().find(|r| r.slot == slot)?;
    Some(match reference.lost? {
        Loss::Close(owner) => Fact::End(owner),
        Loss::Move(id)
        | Loss::Borrow(id)
        | Loss::Read(id)
        | Loss::SharedBorrow(id)
        | Loss::Update(id)
        | Loss::Reservation(id) => Fact::Event(id),
        Loss::Activation(call) => {
            let issue = reference.obstacle()?;
            Fact::Release(reservation(f, h, issue, call).0)
        }
        Loss::Replace(id) => match &h.events[id].action {
            Write { target, input }
            | Store { target, input, .. }
            | WriteField { target, input, .. } => installation(f, h, id, *target, input),
            _ => Fact::Event(id),
        },
    })
}

// An incoming value normally dates the receiving dot. Private
// storage across a block close and an intervening release can
// require two distinct marks. Use that same decision for the cut
// at which each member of the receiving family becomes available.
fn delayed_pointer(f: &Function, h: &History, k: Id, write: Id, target: Place) -> bool {
    let dest = &f.bindings[target.slot];
    dest.ty.is_mutable_reference()
        && dest.token == target.token
        && (k + 1 != write
            || h.events[k].row != h.events[write].row
            || h.departures().any(|c| c.cut == write))
}

fn installation(f: &Function, h: &History, write: Id, target: Place, input: &Input) -> Fact {
    match *input {
        Input::From(k)
            if !delayed_pointer(f, h, k, write, target)
                && !indirect::separate(h, k, write, target) =>
        {
            Fact::Event(k)
        }
        _ => Fact::Event(write),
    }
}

fn argument(h: &History, operand: Id) -> Site {
    match h.events[operand].action {
        Read { source, .. } | Borrow { source, .. } | Load { source, .. } => source.token,
        _ => unreachable!("saved reference operand"),
    }
}

// A pointer can be lost at the write or at the preceding drop.
// Between them there can be a tuple assembly but no other write.
fn assignment(h: &History, start: Id) -> (Site, bool, Option<&history::Selection>) {
    h.events[start..]
        .iter()
        .find_map(|e| match e.action {
            Write { target, .. } => Some((target.token, false, None)),
            WriteField {
                target, ref field, ..
            } => Some((target.token, false, Some(field))),
            Store {
                target, ref field, ..
            } => Some((target.token, true, field.as_ref())),
            _ => None,
        })
        .expect("a replacement or update has an installation")
}

fn last_use(f: &Function, h: &History, end: Id) -> Site {
    match h.events[end].action {
        Read { source, .. } | Load { source, .. } => source.token,
        Write { target, .. } | Store { target, .. } | DropThrough { target, .. } => target.token,
        Inspect { slot, .. } => f.bindings[slot].token,
        Retire { slot } => last_byte(f.bindings[slot].scope),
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
    fn invalid(
        &self,
        answer: &history::Answer,
        name: String,
        hidden: Option<(String, String)>,
        links: &mut Vec<Site>,
    ) -> Line {
        let (h, f, body) = (self.h, self.f, &self.body);
        let loss = answer.invalid.unwrap();

        let State::Full(receipt) = answer.state else {
            unreachable!()
        };
        let k = h.shared.references[&receipt]
            .obstacle()
            .expect("loss on a local issue");
        let owner = &f.bindings[h.shared.loans[&k].owner];
        // The earlier issue supplies a link. The later access
        // determines whether to name r or what r points to.
        let address = |i: Id| {
            let Borrow { source, access, .. } = h.events[i].action else {
                unreachable!("expected an address");
            };
            (source.token, access.through)
        };
        let conflict = |i: Id, kind| {
            let (site, through) = address(i);
            // The displayed arrow can belong to an entire format
            // invocation. Cite the same operand we underline.
            (kind, site.first, site, through)
        };
        let mut selection = None;
        let (cause, row, site, through) = match loss {
            Loss::Move(i) => {
                selection = h.events[i].action.selection().map(|(_, s)| s);
                (
                    Change::Move(selection.map(|s| s.spelling.clone())),
                    h.events[i].row,
                    argument(h, i),
                    false,
                )
            }
            Loss::Replace(i) => {
                let (site, through, field) = assignment(h, i);
                selection = field;
                (
                    Change::Assignment(field.map(|f| f.spelling.clone())),
                    h.events[i].row,
                    site,
                    through,
                )
            }
            Loss::Close(_) => (Change::End, owner.scope.last, last_byte(owner.scope), false),
            Loss::Borrow(i) | Loss::SharedBorrow(i) | Loss::Reservation(i) => {
                selection = h.events[i].action.selection().map(|(_, s)| s);
                let name = selection.map(|f| f.spelling.clone());
                conflict(
                    i,
                    match loss {
                        Loss::Borrow(_) => Change::Borrow(name),
                        Loss::SharedBorrow(_) => Change::SharedBorrow(name),
                        _ => Change::Reservation(name),
                    },
                )
            }
            Loss::Activation(i) => {
                let (name, path) = &body.calls[&i];
                let (_, end) = reservation(f, h, k, i);
                selection = h.events[end.issue].action.selection().map(|(_, s)| s);
                let (site, through) = address(end.issue);
                let row = h.events[end.after].row;
                let first = path.first.min(site.first);
                (
                    Change::Activation {
                        call: (first < row).then(|| name.clone()),
                        field: selection.map(|s| s.spelling.clone()),
                    },
                    row,
                    if selection.is_some() { site } else { *path },
                    through,
                )
            }
            Loss::Read(i) => {
                let input = &h.events[i];
                selection = input.action.selection().map(|(_, s)| s);
                (
                    Change::Read(selection.map(|s| s.spelling.clone())),
                    input.row,
                    argument(h, i),
                    matches!(input.action, Load { .. }),
                )
            }
            Loss::Update(i) => {
                let (site, through, field) = assignment(h, i);
                selection = field;
                (
                    Change::Update(field.map(|f| f.spelling.clone())),
                    h.events[i].row,
                    site,
                    through,
                )
            }
        };
        let (source, _) = address(k);
        links.extend([owner.token, source]);
        links.extend(h.events[k].action.selection().map(|(_, s)| s.token));
        links.push(site);
        links.extend(selection.map(|f| f.token));
        if let (Loss::Activation(i), Some(_)) = (loss, selection) {
            links.push(body.calls[&i].1);
        }
        Line::Invalid {
            through,
            name,
            owner: owner.label.clone(),
            cause,
            line: row,
            hidden,
        }
    }

    // A shared address can keep a loan alive while pointing at
    // a proper subobject. A fresh issue has its own new starting depth.
    fn narrower(&self, issue: Id, by: Holder) -> bool {
        let h = self.h;
        let (receipt, extra) = match by {
            Holder::Named { receipt, .. } => (receipt, 0),
            Holder::Argument { operand, .. } if operand != issue => {
                match h.events[operand].action {
                    Read {
                        receipt, ref field, ..
                    } => (receipt, field.as_ref().map_or(0, |s| s.path.len())),
                    Borrow { receipt, .. } => (receipt, 0),
                    _ => unreachable!(),
                }
            }
            _ => return false,
        };
        let loan = &h.shared.loans[&issue];
        let depth = |k| h.shared.targets.get(&k).map_or(0, |o| o.path.len());
        let Borrow { ref field, .. } = h.events[issue].action else {
            unreachable!()
        };
        depth(receipt) + extra > depth(loan.receipt) + field.as_ref().map_or(0, |s| s.path.len())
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
        let line = if matches!(answer.state, State::Partial(_)) || separate {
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
            let mut last = 0;
            let mut holders = Vec::new();
            let mut restriction = Restriction::default();
            let mut calls = std::collections::BTreeSet::new();
            for d in &answer.demands {
                last = last.max(self.until[&d.issue]);
                let Borrow { access, .. } = h.events[d.issue].action else {
                    unreachable!()
                };
                restriction.through = access.through;
                if access.kind == BorrowKind::Shared && self.narrower(d.issue, d.by) {
                    restriction.indirect = true;
                }
                let label = match d.by {
                    Holder::Storage { .. } => unreachable!("storage ends are not keepers"),
                    Holder::Named { slot: s, receipt } => {
                        if access.kind == BorrowKind::Mutable
                            && (!f.bindings[s].ty.is_mutable_reference()
                                || h.shared.references[&receipt].origin != Origin::Issue(d.issue))
                        {
                            restriction.indirect = true;
                        }
                        links.push(f.bindings[s].token);
                        f.bindings[s].label.clone()
                    }
                    Holder::Argument { operand, call } => {
                        if access.kind == BorrowKind::Mutable
                            && (operand != d.issue || h.shared.weakens(operand))
                        {
                            restriction.indirect = true
                        }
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
                    restriction
                        .mutable
                        .get_or_insert_with(|| (Vec::new(), access.kind))
                        .0
                        .push(label);
                }
            }
            links.push(last_use(f, h, last));
            Line::Borrowed {
                restriction,
                owner: name,
                holders,
                several: answer
                    .demands
                    .iter()
                    .any(|d| d.issue != answer.demands[0].issue),
                until: h.events[last].row,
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
                    let (target, witness) = &self.addresses[&receipt];
                    links.extend_from_slice(witness);
                    let target = target.clone();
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
        let claim = Claim::AtBreak(line, answer.permissions(slot, f.parameters));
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
    addresses: BTreeMap<Id, (Referent, Vec<Site>)>,
    body: Body,
    to: Vec<Destination>,
    builds: BTreeMap<Id, construction::Mount>,
    until: BTreeMap<Id, Id>,
    releases: &'a [Id],
}

// The history numbers simultaneous ends in issue order. Display
// each family in postorder. In the lexicographic key a finished
// path sorts after every continuation. Formatting borrows the
// slot and also holds the loan behind its pointer.
fn release_order(shared: &history::Shared) -> Vec<Id> {
    let mut ids: Vec<_> = (0..shared.ends.len()).collect();
    ids.sort_by_cached_key(|&id| {
        let end = shared.ends[id];
        let mut path: Vec<_> = shared.lineage(end.issue).collect();
        if let Some(head) = shared.arguments.get(&end.issue).and_then(|a| a.through) {
            path.extend(shared.lineage(head));
        }
        path.reverse();
        path.push(usize::MAX);
        (end.after, path)
    });
    ids
}

// A mark can lie above or below the row where its change happens.
// An assignment is dated by its operand but happens at the end of
// its statement. A loan ending there waits for it too. A macro
// borrows a name where it's written, but has its dot on the last
// row. A parameter belongs to the body, so nothing above the row of
// its brace settles it. The borrow checker skips code after a final return.
fn unsettled(f: &Function, h: &History, body: &Body) -> Vec<Vec<(usize, usize)>> {
    let mutable = |s: Slot| {
        f.bindings[s].mutable
            || (body.groups.families.contains_key(&s) && f.bindings[s].fields_mutable())
    };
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
            Borrow { source, .. } if mutable(source.slot) => {
                rows[source.slot].push((source.token.first, e.row));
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
                rows[target.slot].push((e.row, finish(target.token)));
            }
            _ => {}
        }
    }
    for end in &h.shared.ends {
        let owner = h.shared.loans[&end.issue].owner;
        let token = match h.events[end.after].action {
            Inspect { slot, .. } => f.bindings[slot].token,
            Write { target, .. } | Store { target, .. } => target.token,
            _ => continue,
        };
        // An exclusive reborrow stops even a shared use of the
        // pointer, whether or not that pointer can be reassigned.
        let exclusive = matches!(h.events[end.issue].action,
            Borrow { access, .. } if access.kind == BorrowKind::Mutable);
        if exclusive || mutable(owner) {
            rows[owner].push((h.events[end.after].row, finish(token)));
        }
    }
    for r in h.shared.references.values() {
        match r.lost {
            Some(Loss::Replace(k) | Loss::Update(k)) => {
                rows[r.slot].push((h.events[k].row, finish(assignment(h, k).0)));
            }
            // The formatting dot is at completion. The sentence
            // names the operand, where the loss can already occur.
            Some(Loss::SharedBorrow(k)) => {
                rows[r.slot].push((argument(h, k).first, h.events[k].row));
            }
            _ => (),
        }
    }
    rows
}

pub(super) fn body(file: &File, owner: u32, heading: Site, f: &Function, h: &History) -> Body {
    let mut b = Body {
        owner,
        top: heading.first,
        bottom: f.body.block.last,
        groups: crate::steps::groups::Groups::new(f, &h.events, &h.gaps, &h.parts),
        columns: vec![],
        bends: BTreeMap::new(),
        omitted: Default::default(),
        tokens: vec![],
        prefixes: h
            .events
            .iter()
            .filter_map(|e| {
                let (_, s) = e.action.occurrence()?;
                (!s.prefix.is_empty()).then(|| ((s.token.start, s.token.end), s.prefix.clone()))
            })
            .collect(),
        calls: BTreeMap::new(),
        intervals: (0..f.bindings.len()).map(|_| vec![]).collect(),
        moments: vec![],
    };
    let mut unsettled = unsettled(f, h, &b);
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
            invalid: invalidated(f, h, slot),
            hidden: vec![],
            unsettled: std::mem::take(&mut unsettled[slot]),
        });
        b.tokens.push((var.token, Port::Column(slot)));
    }

    b.field_headings(f, h);
    // A consumer occurs after the operation that supplies it, sometimes
    // many steps after. Record the relation once, then walk in producer order.
    let mut to = vec![Destination::Unused; h.events.len()];
    let mut dropped = vec![None; f.bindings.len()];
    for (id, e) in h.events.iter().enumerate() {
        match &e.action {
            // The implicit copy shares its single token with the write.
            Read {
                mode: Mode::Update, ..
            }
            | Load { implicit: true, .. } => {}
            Read { source, .. } | Borrow { source, .. } | Load { source, .. } => {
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
                    b.tokens.push((source.token, Port::Column(source.slot)));
                    if let Some((p, field)) = e.action.selection() {
                        let s = b.groups.column(p.subject(Some(field)));
                        b.tokens
                            .extend(field.tokens().map(|token| (token, Port::Column(s))));
                    }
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
            Write { target, input }
            | WriteField { target, input, .. }
            | Store { target, input, .. } => {
                if let Input::From(i) = input {
                    to[*i] = Destination::Store(id, *target);
                }
                if target.token != f.bindings[target.slot].token {
                    b.tokens.push((target.token, Port::Column(target.slot)));
                    if let Some(s) = e.action.destination_field() {
                        let col = b.groups.column(target.subject(Some(s)));
                        b.tokens
                            .extend(s.tokens().map(|token| (token, Port::Column(col))));
                    }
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
                    slot - b.groups.named() + 1,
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
        .map(|end| {
            // This date speaks about the borrow of the object, even
            // if the intermediate pointer will have left the page.
            let last = match end.by {
                Holder::Storage { last, .. } => last,
                Holder::Named { .. } | Holder::Argument { .. } => end.after,
            };
            (end.issue, last)
        })
        .collect();
    let releases = release_order(&h.shared);
    let mut book = Book {
        releases: &releases,
        addresses: indirect::addresses(f, h),
        f,
        h,
        body: b,
        builds: construction::mounts(f, h, &to),
        to,
        until,
    };
    for (i, gap) in h.gaps.iter().enumerate() {
        for (&slot, answer) in gap.active.iter().zip(&gap.slots) {
            book.field_intervals(i, slot, gap, answer);
            let word = book.explanation(i, slot, answer);
            let brush = book.brush(answer);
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
    book.remainders();
    book.field_labels();
    book.bends();
    book.body
}

impl Book<'_> {
    fn named(&self, slot: Slot, word: Word, after: Brush) -> Dot {
        Dot {
            slot,
            label: None,
            installs: false,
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
                    cause: Cause::Replace(_) | Cause::Field { .. },
                    ..
                } | DropThrough { .. }
            )
        })
    }

    fn receipt(&self, write: Id, target: Place, word: Word) -> Dot {
        let slot = target.slot;
        if matches!(self.h.events[write].action, Store { .. }) {
            let mut dot = self.starred(write, self.receiving(write, target).0, word);
            dot.drop = self.replaced(write);
            return dot;
        }
        let (col, label, ty) = self.receiving(write, target);
        let mut dot = self.named(col, word, held(self.f, slot));
        dot.installs = true;
        if let Some(prev) = self.replaced(write) {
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
        let signs = [from, to]
            .into_iter()
            .filter_map(|port| {
                let caption = match port {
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
            fields: [None, None],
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
                .is_some_and(|a| matches!(a.word.fact, Fact::Event(k) if k + 1 == id))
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
        let subject = self.body.groups.place(s);
        let mut brush = if subject.field.is_some() && self.f.bindings[subject.slot].fields_mutable()
        {
            Brush::Full
        } else {
            held(self.f, s)
        };
        for (rank, &id) in self.releases.iter().enumerate() {
            let end = self.h.shared.ends[id];
            if self.h.shared.loans[&end.issue]
                .place()
                .overlaps(subject, &self.f.bindings[subject.slot].members)
                && end.issue <= at.0
                && at < (end.after, Some(rank))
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
        still: Option<BorrowedPlace>,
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
            // Require one consecutive arrow per event, regardless of
            // how it obtained its input. A copy through a pointer
            // qualifies. An intervening release takes its own place
            // in this sequence, even if it concerns another column.
            if !m.column_input(call, row).is_some_and(|a| {
                !a.moved && matches!(a.word.fact, Fact::Event(k) | Fact::Direct(k, _) if k == i)
            }) {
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
        let (first, end) = h
            .shared
            .ends
            .iter()
            .enumerate()
            .find(|(_, e)| matches!(e.by, Holder::Storage { slot: s, .. } if slot == s))?;
        let issues: Vec<_> = h.shared.ends[first..]
            .iter()
            .take_while(|e| e.after == end.after)
            .map(|e| e.issue)
            .collect();
        let root = h.shared.lineage(end.issue).last().unwrap();
        let base = &self.f.bindings[h.shared.loans[&root].owner];
        // A retired pointer may have lent two different fields. Keep the
        // outermost grants alive, not every prefix of their addresses.
        let mut roots = BTreeMap::new();
        for &issue in &issues {
            let k = h.shared.lineage(issue).last().unwrap();
            roots.entry(h.shared.loans[&k].place()).or_insert(k);
        }
        let mut owners = vec![];
        let mut selected = vec![];
        for (p, k) in roots {
            if let Some((_, s)) = h.events[k].action.selection() {
                owners.push(SurvivingPlace::Named(self.operand_name(k, p.slot)));
                selected.push(s.token);
            } else if base.ty.is_mutable_reference() {
                owners.push(SurvivingPlace::Pointee(base.label.clone()));
            } else {
                owners.push(SurvivingPlace::Named(base.label.clone()));
            }
        }
        let mut keep = std::collections::BTreeSet::new();
        for e in &h.events[end.after + 1..] {
            let (Read { receipt, .. }
            | Borrow { receipt, .. }
            | Load { receipt, .. }
            | Store { receipt, .. }
            | DropThrough { receipt, .. }) = e.action
            else {
                continue;
            };
            if receipt >= end.after {
                continue;
            }
            let Some(r) = h.shared.references.get(&receipt) else {
                continue;
            };
            if let Origin::Issue(head) = r.origin {
                if h.shared
                    .lineage(head)
                    .any(|k| issues.binary_search(&k).is_ok())
                {
                    keep.insert(r.slot);
                }
            }
        }
        let held = keep
            .iter()
            .map(|&s| self.f.bindings[s].label.clone())
            .collect();
        let pending: std::collections::BTreeSet<_> = h
            .shared
            .arguments
            .range(..end.after)
            .filter_map(|(_, &arg)| {
                (arg.call > end.after
                    && h.shared
                        .kept(arg)
                        .any(|issue| issues.binary_search(&issue).is_ok()))
                .then_some(arg.call)
            })
            .collect();
        let waiting = pending
            .iter()
            .map(|k| self.body.calls[k].0.clone())
            .collect();
        let claim = Claim::Survives {
            owners,
            held,
            waiting,
        };
        let mut word = Word::new(Fact::Storage(first, issues.len()), claim, base.token);
        for field in selected {
            word = word.also(field);
        }
        for k in issues {
            let Borrow { source, .. } = h.events[k].action else {
                unreachable!()
            };
            word = self.link_field(k, word.also(source.token));
        }
        for s in keep {
            word = word.also(self.f.bindings[s].token)
        }
        for k in pending {
            word = word.also(self.body.calls[&k].1)
        }
        Some(word)
    }

    fn loan_name(&self, id: Id, slot: Slot) -> String {
        let Borrow { access, .. } = self.h.events[id].action else {
            unreachable!()
        };
        let name = self.operand_name(id, slot);
        if access.through && self.h.shared.loans[&id].field.is_none() {
            format!("what {name} points to")
        } else {
            name
        }
    }

    fn release(&mut self, rank: usize, id: Id, end: &history::LoanEnd) {
        let issue = end.issue;
        let loan = &self.h.shared.loans[&issue];
        let root = loan.owner;
        let owner = self.body.groups.column(loan.place());
        let after = self.access(owner, (end.after, Some(rank)));
        let direct = matches!(end.by, Holder::Argument { operand, .. } if operand == issue);
        // Test the state after the whole operation. Two arrows on
        // separate tracks can end at the very same return.
        // Name the place that stays borrowed from the remaining
        // issue, independently of the place being released.
        let mut still = None;
        let mut names = BTreeMap::new();
        for other in &self.h.shared.ends {
            if other.issue > end.after || other.after <= end.after {
                continue;
            }
            let waiting = &self.h.shared.loans[&other.issue];
            if waiting.owner != root {
                continue;
            }
            let Borrow { access, .. } = self.h.events[other.issue].action else {
                unreachable!("end without an issue")
            };
            still = Some(access.place());
            names
                .entry((waiting.field, access.through))
                .or_insert_with(|| self.loan_name(other.issue, root));
        }
        if names.len() > 1
            || names
                .keys()
                .any(|(field, _)| loan.field.is_some() || field.is_some())
        {
            still = Some(BorrowedPlace::Named(names.into_values().collect()));
        }
        if direct && self.join_return(id, end, owner, after, still.clone()) {
            return;
        }
        let label = self.operand_name(issue, owner);
        let Borrow { source, access, .. } = self.h.events[issue].action else {
            unreachable!()
        };
        let access = access.named(loan.field.is_some());
        let (from, claim) = match end.by {
            Holder::Storage { .. } => return, // paid on the pointer's closing dot
            Holder::Named { slot: s, .. } => (
                Port::Column(s),
                Claim::Release {
                    access,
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
        word = self.link_field(issue, word);
        if let Holder::Argument { call, .. } = end.by {
            for (&arg, w) in &self.h.shared.arguments {
                if w.call == call && self.h.shared.kept(*w).any(|k| k == issue) {
                    word = word.also(argument(self.h, arg));
                }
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
                    }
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
                if self.h.events[id].action.selection().is_some()
                    || self
                        .h
                        .shared
                        .references
                        .values()
                        .any(|r| r.lost == Some(Loss::Read(id)))
                {
                    let word = Word::new(
                        Fact::Event(id),
                        Claim::Read(self.operand_name(id, s)),
                        token,
                    );
                    let dot = self.named(s, self.link_field(id, word), self.access(s, (id, None)));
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
        if let Destination::Unused = receiver {
            match from {
                Port::Column(slot) => {
                    let name = self.operand_name(id, slot);
                    let (claim, after) = if moved {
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
                Claim::IndirectCopy(self.pointed(id), ReadFor::Transfer(to))
            }
            (None, Port::Column(s)) => {
                let name = self.operand_name(id, s);
                if moved {
                    Claim::Move(name, to)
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
            (None, Port::Function(_)) => match to {
                To::Caller => Claim::Return(ty.clone()),
                To::Named(name) => Claim::Assigned(name, ty.clone()),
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
        if let (Port::Function(_), Port::Function(_)) = (from, dest) {
            if ty.marked_result() {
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
            Destination::Temporary(s) => dots.push(self.named(s, word.clone(), Brush::Double)),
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
        if !delayed_pointer(self.f, h, k, write, p) {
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
                line: h.events[k].row,
            }
        };
        let word = self
            .link_field(k, Word::new(Fact::Event(id), claim, source.token))
            .also(p.token)
            .also(last_byte(close.block));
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

    fn events(&mut self, dropped: &[Option<Id>]) {
        let f = self.f;
        let h = self.h;
        let mut discarded = f.discards.iter().map(|&s| last_byte(s));
        let mut closes = h.departures().peekable();
        let mut constants = construction::constants(h).into_iter().peekable();
        let mut ends = self.releases.iter().copied().enumerate().peekable();
        for id in 0..=h.events.len() {
            while let Some((rank, release)) = ends.next_if(|&(_, k)| h.shared.ends[k].after < id) {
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
                        State::Partial(_) => self.partial_exit(slot, dropped[slot]),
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
                        label: None,
                        installs: false,
                        own_track: false,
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
                // After a partial move the question is precisely which
                // values die, and when. Give each actual destruction
                // its own height. Names without one close together.
                if !h.parts.remaining.is_empty() {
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
                Inspect { .. } | Retire { .. } | Complete { .. } => continue,
                Borrow { source, field, .. }
                | Read {
                    source,
                    field: field @ Some(_),
                    mode: Mode::Share,
                    ..
                } => {
                    let access = match e.action {
                        Borrow { access, .. } => access.named(field.is_some()),
                        _ => history::Access::SHARED,
                    };
                    let col = self.body.groups.column(source.subject(field.as_ref()));
                    let subject = self.operand_name(id, col);
                    if let Destination::Argument(call) = self.to[id] {
                        let (name, path) = &self.body.calls[&call];
                        let mut links = Vec::new();
                        let readers = h.shared.at_reservation.get(&id).map(|earlier| {
                            let mut distinct = std::collections::BTreeSet::new();
                            let mut holders = Vec::new();
                            let mut targets = vec![];
                            let mut projected = field.is_some();
                            for receipt in earlier {
                                let r = &h.shared.references[receipt];
                                if let Origin::Issue(k) = r.origin {
                                    distinct.insert(k);
                                    let indirect = self.narrower(
                                        k,
                                        Holder::Named {
                                            slot: r.slot,
                                            receipt: *receipt,
                                        },
                                    );
                                    targets.push(crate::steps::words::ReaderTarget {
                                        place: self.loan_name(k, source.slot),
                                        indirect,
                                    });
                                    projected |= indirect || h.shared.loans[&k].field.is_some();
                                }
                                let b = &f.bindings[r.slot];
                                links.push(b.token);
                                holders.push(b.label.clone());
                            }
                            Readers {
                                holders,
                                loans: distinct.len(),
                                targets: projected.then_some(targets),
                            }
                        });
                        let claim =
                            Claim::CallBorrow {
                                field: field.as_ref().map(|_| subject.clone()),
                                readers,
                                access,
                                closes: h.shared.ends.iter().any(|e| {
                                    e.issue == id && matches!(e.by, Holder::Storage { .. })
                                }),
                                weakened: h.shared.weakens(id),
                                joined: false,
                                still: None,
                                call: name.clone(),
                                owner: f.bindings[source.slot].label.clone(),
                            };
                        let mut word = Word::new(fact, claim, source.token);
                        if let Some(s) = field {
                            word = word.also(s.token);
                        }
                        word = word.also(*path);
                        for link in links {
                            word = word.also(link);
                        }
                        let dot = self.named(col, word.clone(), self.access(col, (id, None)));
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
                    let claim = Claim::Borrow {
                        access,
                        weakened: access.kind == BorrowKind::Mutable
                            && !f.bindings[p.slot].ty.is_mutable_reference(),
                        name: f.bindings[p.slot].label.clone(),
                        owner: subject,
                    };
                    let word = self
                        .link_field(id, Word::new(fact, claim, source.token))
                        .also(p.token);
                    let dots = vec![
                        self.named(col, word.clone(), self.access(col, (id, None))),
                        self.receipt(write, p, word.clone()),
                    ];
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
                | Write { target, input }
                    if matches!(input, Input::From(k) if indirect::separate(h,*k,id,*target)) =>
                {
                    self.receive_copy(id, *target, input)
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
                Write {
                    target,
                    input: Input::Constant | Input::Computed(_),
                }
                | WriteField {
                    target,
                    input: Input::Constant | Input::Computed(_),
                    ..
                } => {
                    let (_, label, ty) = self.receiving(id, *target);
                    let word = self.link_field(
                        id,
                        Word::new(fact, Claim::Assigned(label, ty), target.token),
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
                        slot - self.body.groups.named() + 1,
                    );
                    let token = discarded
                        .next()
                        .expect("each discarded value ends at a statement");
                    Dot {
                        slot,
                        label: None,
                        installs: false,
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
                Compute { .. }
                | WriteField { .. }
                | Write { .. }
                | Return { .. }
                | Drop { .. }
                | Store { .. }
                | DropThrough { .. } => continue,
            };
            self.body.moments.push(Moment::dots(row, vec![dot]));
        }
    }
}
