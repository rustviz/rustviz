//! Obligations, computed from consumers. A write, argument, return
//! or discard names the exact value it consumes. Look up its producer
//! there. In particular a delayed argument never reads the slot again.
//! This pass uses no x or y coordinates and no proposed sign or dot.
mod arms;
mod construction;
mod excerpt;
mod literals;
pub(super) use excerpt::excerpt;
mod reservations;
mod results;
mod subjects;
pub(super) use arms::arm_label;
pub(super) use results::{results, ResultPlace};
pub(super) use subjects::{subjects, Tested};

use super::super::{
    history::{Action, Cause, Holder, Input, Label, Loss, Mode, Origin, Selector, State},
    words::{
        BorrowKind, Change as Why, Exit, Ground, Hidden, Referent, Restriction, To,
        Transfer as Behaviour,
    },
    written,
};
use super::captions::{Fact, Sentence};
use super::*;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Subject {
    Slot(Slot),
    Call(Id),
    Build(Id, usize),
    Caller,
    Literal,
}

impl Subject {
    pub fn key(self, owner: u32) -> String {
        match self {
            Self::Slot(slot) => format!("v{owner}-{slot}"),
            Self::Call(id) => format!("f{owner}-{id}"),
            Self::Build(id, _) => format!("d{owner}-{id}"),
            Self::Caller => "caller".into(),
            Self::Literal => "literal".into(),
        }
    }

    pub fn color(self) -> usize {
        match self {
            Self::Slot(s) => s % 12 + 1,
            Self::Call(id) => (id + 3) % 12 + 1,
            Self::Build(_, n) => [6, 12, 4, 5][(n - 1) % 4],
            _ => 1,
        }
    }
}

pub(super) fn ink(color: usize) -> String {
    format!("--ink:var(--rv-c{color})")
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Control,
    Waiting,
    ReadWrite,
    Read,
    Hidden,
    None,
}

pub(super) struct Change {
    pub order: usize,
    pub row: usize,
    pub destruction: Option<Id>,
    pub words: Vec<Sentence>,
    pub after: Option<Access>,
}

pub(super) struct Interval {
    pub first: usize,
    pub last: usize,
    pub word: Sentence,
    pub state: Access,
}

pub(super) struct Column {
    kind: Kind,
    pub label: String,
    pub title: Vec<Sentence>,
    pub scope: Option<(Site, Sentence)>,
    pub changes: Vec<Change>,
    pub intervals: Vec<Interval>,
    pub shadows: Vec<(usize, Option<usize>)>,
    // The row of a change's dot and that of the change, if they
    // differ. Nothing in between has an answer to show.
    pub unsettled: Vec<(usize, usize)>,
    full: Access,
}

impl Column {
    pub fn result(&self) -> bool {
        self.full == Access::Waiting
    }

    fn add(&mut self, order: Id, row: usize, word: Sentence, after: Access) {
        self.changes.push(Change {
            order,
            row,
            words: vec![word],
            destruction: None,
            after: Some(after),
        });
    }

    fn install(&mut self, order: Id, row: usize, word: Sentence, drop: Option<(Id, Site)>) {
        let mut words = vec![];
        if let Some((id, token)) = drop {
            words.push(Sentence::event(
                id,
                Claim::Replaced(self.label.clone(), self.kind.clone()),
                token,
            ));
        }
        words.push(word);
        self.changes.push(Change {
            order,
            row,
            words,
            destruction: drop.map(|(d, _)| d),
            after: Some(self.full),
        });
    }

    fn close(&mut self, order: Id, row: usize, word: Sentence, destruction: Option<Id>) {
        self.changes.push(Change {
            order,
            row,
            words: vec![word],
            destruction,
            after: None,
        });
    }
}

pub(super) struct Transfer {
    pub row: usize,
    pub from: Subject,
    pub to: Subject,
    pub moves: bool,
    pub word: Sentence,
    pub sign: Vec<Sentence>,
}

pub(super) struct Diamond {
    pub number: usize,
    pub label: String,
    pub identity: Sentence,
}

// A standing ƒ can mark the result of its own call, or the
// delivery of a scalar operand in a selected arm. Index by the
// event that paid for the sign. Several signs can name one call.
pub(super) struct FreeSign {
    pub call: Id,
    pub row: usize,
    pub consumer: Option<Id>,
    pub word: Sentence,
}

#[derive(Default)]
pub(super) struct Contract {
    pub columns: Vec<Column>,
    pub omitted: BTreeSet<Slot>,
    pub requests: Vec<(usize, bool)>,
    pub transfers: BTreeMap<Id, Transfer>,
    pub free: BTreeMap<Id, FreeSign>,
    pub calls: BTreeMap<Id, (String, Site)>,
    pub builds: BTreeMap<Id, Diamond>,
    pub loose: BTreeMap<Fact, (Subject, usize, Sentence)>,
    pub groups: BTreeMap<Fact, Fact>,
    // Per-visit inverses of branching glyph keys. Each must identify
    // exactly one local event, even if captions happen to be equal.
    pub printed: BTreeMap<Fact, Id>,
    fresh: BTreeMap<Id, (Id, written::Place)>,
    // Exact exceptions derived from the field text and its operand.
    pub direct_literals: BTreeSet<(Id, usize)>,
    // (call, issue) -> all the operands by which that call holds it.
    held: BTreeMap<(Id, Id), Vec<(Id, Site)>>,
}

// These are projections of the checked MIR classification. Use
// them for geometry, for the account of drops and for reading prose.
fn behaviour(ty: &Kind) -> Behaviour {
    match ty {
        Kind::Value(Ground::Whole(w)) => w.transfer,
        Kind::Value(Ground::String) => Behaviour::MoveWithDrop,
        Kind::Mutable(_) => Behaviour::Move,
        Kind::Value(_) | Kind::Shared(_) => Behaviour::Copy,
    }
}

pub(super) fn takes(ty: &Kind) -> bool {
    behaviour(ty) != Behaviour::Copy
}

pub(super) fn drops(ty: &Kind) -> bool {
    behaviour(ty) == Behaviour::MoveWithDrop
}

pub(super) fn reference(ty: &Kind) -> bool {
    matches!(ty, Kind::Shared(_) | Kind::Mutable(_))
}

// Even a Copy ADT or a pair with no drop glue has an identifiable
// result. The consumer decides whether the delivery needs an arrow,
// a joined sign, or a separate end.
fn whole(ty: &Kind) -> bool {
    matches!(ty, Kind::Value(Ground::String | Ground::Whole(_)))
}

fn supply<'a>(f: &'a Function, h: &'a History, id: Id) -> Result<&'a Kind> {
    Ok(
        match &h.events.get(id).context("unknown producer")?.action {
            Action::Read { source, .. } => &f.bindings[source.slot].ty,
            Action::Call { result, .. } | Action::Build { result, .. } => result,
            _ => bail!("discard without a whole producer"),
        },
    )
}

fn spelling(raw: &str) -> String {
    // Retain whole non-trivia tokens. Adjacent identifiers around
    // the qualification keyword "as" need separators.
    let mut name = String::new();
    let mut rest = raw;
    for t in tokenize(raw, FrontmatterAllowed::No) {
        let (word, next) = rest.split_at(t.len as usize);
        rest = next;
        if matches!(
            t.kind,
            K::LineComment { .. } | K::BlockComment { .. } | K::Whitespace
        ) {
            continue;
        }
        if word == "as" {
            name.push_str(" as ");
        } else {
            name.push_str(word);
        }
    }
    name
}

fn end_token(file: &File, s: Site, expected: &str) -> Result<Site> {
    let end = s.end;
    ensure!(
        fragment(file, s).is_some_and(|text| text.ends_with(expected)),
        "missing {expected}"
    );
    Ok(Site {
        first: s.last,
        last: s.last,
        start: end - expected.len(),
        end,
    })
}

// A directly forwarded or unkept call result can be silent only for
// these primitive types. In particular a reference carries a loan even
// if it has no drop glue. Don't ask the artist whether a sign was owed.
fn scalar(ty: &Kind) -> bool {
    use Ground::*;
    match ty {
        Kind::Value(
            I8 | I16 | I32 | I64 | I128 | Isize | U8 | U16 | U32 | U64 | U128 | Usize | F32 | F64
            | Char | Bool | Unit,
        ) => true,
        Kind::Value(String | Str | Whole(_)) | Kind::Shared(_) | Kind::Mutable(_) => false,
    }
}

// Exactly one target is possible. Even two copies of one variable
// in one call have different source event numbers.
enum Destination<'a> {
    Argument(Id),
    Saving(Id, &'a ResultPlace),
    Discard(Slot),
    Binding(Id, written::Place, Option<Id>),
    Return,
}

// Compare a change at the start of an arm even with a close at
// the same event cut. The byte within the cut gives their order.
fn completion(h: &History, end: &history::LoanEnd) -> (Id, usize) {
    match end.point {
        history::End::Use(u) => (u.after, usize::MAX),
        history::End::Entry { turn, .. } => {
            let t = &h.turns[turn];
            (t.start, t.fork.test.end)
        }
    }
}

fn position(h: &History, d: &Change) -> ((Id, usize), Option<usize>) {
    match d.words[0].fact {
        Fact::Release(id) => (completion(h, &h.shared.ends[id]), Some(id)),
        Fact::End(_) => ((d.order, d.words[0].sites[0].end), None),
        _ => ((d.order, usize::MAX), None),
    }
}

impl Contract {
    pub fn key(&self, owner: u32, p: Subject) -> String {
        match p {
            Subject::Call(k) if !self.printed.is_empty() => {
                Subject::Call(self.calls[&k].1.start).key(owner)
            }
            _ => p.key(owner),
        }
    }

    pub fn project(&mut self, h: &History) -> Result<()> {
        for (&id, (_, s)) in &self.calls {
            ensure!(
                self.printed.insert(Fact::Function(s.start), id).is_none(),
                "ambiguous call"
            );
        }
        for word in self
            .transfers
            .values_mut()
            .flat_map(|t| std::iter::once(&mut t.word).chain(&mut t.sign))
            .chain(self.free.values_mut().map(|s| &mut s.word))
        {
            let before = word.fact;
            *word = word.printed();
            let event = match before {
                Fact::Event(id) | Fact::Direct(id, _) => Some(id),
                Fact::Release(end) => Some(h.events.len() + end),
                _ => None,
            };
            if let Some(id) = event {
                ensure!(
                    self.printed.insert(word.fact, id).is_none_or(|k| k == id),
                    "ambiguous transfer"
                );
            }
        }
        Ok(())
    }

    pub fn name(&self, p: Subject) -> &str {
        match p {
            Subject::Slot(s) => &self.columns[s].label,
            Subject::Call(i) => &self.calls[&i].0,
            Subject::Build(i, _) => &self.builds[&i].label,
            Subject::Caller => "caller",
            Subject::Literal => "literal",
        }
    }

    fn use_input(
        &mut self,
        h: &History,
        id: Id,
        to: Destination<'_>,
        seen: &mut BTreeSet<Id>,
    ) -> Result<()> {
        use Subject::*;
        ensure!(seen.insert(id), "reused operand {id}");
        if matches!(h.events[id].action, Action::Build { .. }) {
            return self.deliver(h, id, to);
        }
        let e = &h.events[id];
        let row = e.row;
        let (from, origin, moves) = match e.action {
            Action::Read {
                source, ref mode, ..
            } => {
                let by_move = *mode == Mode::Move;
                ensure!(
                    *mode != Mode::Update && by_move == takes(&self.columns[source.slot].kind),
                    "wrong read mode"
                );
                (Slot(source.slot), source.token, by_move)
            }
            Action::Borrow { source, .. } => (Slot(source.slot), source.token, false),
            Action::Call {
                path, ref result, ..
            } => (Call(id), path, takes(result)),
            _ => bail!("invalid operand"),
        };
        let (dest, token) = match to {
            Destination::Argument(i) => (Call(i), Some(self.calls[&i].1)),
            Destination::Discard(s) => (Slot(s), None),
            Destination::Saving(_, r) => (Slot(r.slot), Some(r.anchor)),
            Destination::Binding(_, p, _) => (Slot(p.slot), Some(p.token)),
            Destination::Return => (Caller, None),
        };
        let target = if let Destination::Saving(_, r) = to {
            To::Named(format!("the result of the {} expression", r.keyword))
        } else if dest == Caller {
            To::Caller
        } else {
            To::Named(self.name(dest).into())
        };
        let who = self.name(from).to_owned();
        let claim = match (from, moves) {
            (Slot(_), true) => Claim::Move(who, target),
            (Slot(_), false) if matches!(e.action, Action::Borrow { .. }) => match dest {
                Slot(_) => Claim::Borrow {
                    owner: who,
                    name: self.name(dest).into(),
                },
                Call(i) => {
                    ensure!(
                        h.shared
                            .arguments
                            .get(&id)
                            .is_some_and(|a| a.issue == id && a.call == i),
                        "misdirected direct borrow"
                    );
                    let Action::Borrow { access, .. } = e.action else {
                        bail!("missing loan")
                    };
                    Claim::CallBorrow {
                        readers: Vec::new(),
                        access,
                        joined: false,
                        still: false,
                        owner: who,
                        call: self.name(dest).into(),
                    }
                }
                _ => bail!("borrow without receiver"),
            },
            (Slot(_), false) => Claim::Copy(who, target),
            (Call(_), _) => {
                let Action::Call { result, .. } = &e.action else {
                    bail!("missing result")
                };
                if !scalar(result) {
                    Claim::Result(who, result.clone(), target)
                } else {
                    match dest {
                        Call(_) => return Ok(()), // directly forwarded scalar
                        Caller if *result == Kind::Value(Ground::Unit) => return Ok(()),
                        Caller => Claim::Return(result.clone()),
                        Slot(_) if matches!(to, Destination::Saving(..)) => {
                            Claim::Provides(result.clone())
                        }
                        _ => Claim::Assigned(self.name(dest).into(), result.clone()),
                    }
                }
            }
            _ => bail!("unexpected producer"),
        };
        let word = Sentence::event(id, claim, origin).to(token);

        if let (Action::Call { args, .. }, Call(consumer)) = (&e.action, dest) {
            // Only a direct argument read immediately before the
            // return can date both the input and the forwarded value.
            let last = args.iter().find_map(|v| match *v {
                Input::From(k)
                    if k + 1 == id
                        && h.closes
                            .iter()
                            .all(|end| end.slots.is_empty() || end.cut != id)
                        && h.events[k].row == row
                        && matches!(h.events[k].action, Action::Read { .. }) =>
                {
                    Some(k)
                }
                _ => None,
            });
            if let Some(k) = last {
                let arrow = self
                    .transfers
                    .get_mut(&k)
                    .context("missing incoming transfer")?;
                arrow.sign = vec![arrow.word.clone(), word];
            } else {
                self.free.insert(
                    id,
                    FreeSign {
                        call: id,
                        row,
                        consumer: Some(consumer),
                        word,
                    },
                );
            }
            return Ok(());
        }
        let mut sign = vec![];
        if let (Call(i), _) | (_, Call(i)) = (from, dest) {
            let (name, path) = &self.calls[&i];
            sign.push(Sentence::at(
                Fact::Function(i),
                Claim::Function(name.clone()),
                *path,
            ));
        }
        if let Slot(s) = from {
            if from != dest {
                let col = &mut self.columns[s];
                col.add(
                    id,
                    row,
                    word.clone(),
                    if moves { Access::None } else { col.full },
                );
            }
        }
        match to {
            Destination::Binding(write, p, drop) => {
                ensure!(row == h.events[write].row, "transfer dates differ");
                self.columns[p.slot].install(write, row, word.clone(), drop.map(|d| (d, p.token)));
            }
            Destination::Discard(s) => self.columns[s].add(id, row, word.clone(), Access::Read),
            Destination::Saving(i, r) => {
                self.columns[r.slot].add(i, row, word.clone(), Access::Waiting)
            }
            _ => {}
        }
        self.transfers.insert(
            id,
            Transfer {
                row,
                from,
                to: dest,
                moves,
                word,
                sign,
            },
        );
        Ok(())
    }

    fn declarations(&mut self, file: &File, f: &Function) -> Result<()> {
        for (slot, b) in f.bindings.iter().enumerate() {
            // Count earlier declaration tokens of this symbol. Using
            // the proposed label throughout would also accept a page
            // consistently numbered in order of initialization.
            let same = f.bindings.iter().filter(|v| v.name == b.name);
            // The listing reader has checked this spelling against
            // the compiler symbol, edition and declaration token.
            let mut label = b.spelling.clone();
            if same.clone().count() > 1 {
                let rank = same.filter(|v| v.token.start <= b.token.start).count();
                label.push_str(&speech::number(rank));
            }
            ensure!(label == b.label, "wrong declaration number");
            let mut title = vec![Sentence::at(
                Fact::Heading(slot),
                Claim::Heading(label.clone(), b.ty.clone()),
                b.token,
            )];
            if !b.mutable {
                title.push(Sentence::at(
                    Fact::Fixed(slot),
                    if matches!(b.ty, Kind::Mutable(_)) {
                        Claim::FixedReference(label.clone())
                    } else {
                        Claim::Fixed(label.clone())
                    },
                    b.token,
                ));
            }
            // Union of the lexical intervals of all later declarations
            // which take over this spelling. A variable in its own
            // initializer is not active there.
            let shadows = f
                .bindings
                .iter()
                .filter(|v| {
                    v.name == b.name
                        && b.declared.end <= v.declared.start
                        && v.declared.end < b.scope.end
                })
                .map(|v| {
                    (
                        v.declared.last,
                        (v.scope.end < b.scope.end).then_some(v.scope.last),
                    )
                })
                .collect();
            // The two compiler walks have agreed on the end of this
            // declaration. Require the actual terminator on the page.
            let scope = if slot < f.parameters || b.declared.last == b.declared.first {
                None
            } else {
                let last = end_token(file, b.declared, ";")?;
                let word = Sentence::at(
                    Fact::Scope(slot),
                    Claim::Scope(label.clone(), last.first),
                    b.token,
                )
                .to(Some(last));
                Some((b.declared, word))
            };
            self.columns.push(Column {
                kind: b.ty.clone(),
                scope,
                label,
                shadows,
                unsettled: vec![],
                title,
                changes: vec![],
                intervals: vec![],
                full: if b.mutable {
                    Access::ReadWrite
                } else {
                    Access::Read
                },
            });
        }
        Ok(())
    }

    // Index every operand by its incident loans. A formatting address
    // can carry both the new issue and that of the reference it reads.
    // The final holder alone would not recover all the required links.
    fn arguments(&mut self, h: &History) -> Result<()> {
        let mut expected = BTreeMap::new();
        for (call, e) in h.events.iter().enumerate() {
            let Action::Call { args, format, .. } = &e.action else {
                continue;
            };
            for input in args {
                let Input::From(id) = *input else { continue };
                ensure!(id < call, "argument position");
                let (source, receipt, address) = match h.events[id].action {
                    Action::Borrow {
                        source, receipt, ..
                    } => (source, receipt, true),
                    Action::Read {
                        source,
                        receipt,
                        mode: Mode::Copy,
                    } => (source, receipt, false),
                    _ => continue,
                };
                let underlying = match h.shared.references.get(&receipt) {
                    Some(r) => {
                        ensure!(r.slot == source.slot, "argument receipt");
                        match r.origin {
                            Origin::Issue(i) => Some(i),
                            _ => None,
                        }
                    }
                    None => None,
                };
                let (issue, through) = if address {
                    ensure!(
                        underlying.is_none() || format.is_some(),
                        "unexpected second address"
                    );
                    (id, underlying)
                } else if let Some(i) = underlying {
                    (i, None)
                } else {
                    continue;
                };
                let saved = history::Waiting {
                    issue,
                    through,
                    call,
                };
                ensure!(expected.insert(id, saved).is_none(), "repeated argument");
                for loan in [Some(issue), through].into_iter().flatten() {
                    self.held
                        .entry((call, loan))
                        .or_default()
                        .push((id, source.token));
                }
            }
        }
        ensure!(expected == h.shared.arguments, "held operands");
        Ok(())
    }

    fn last_token(f: &Function, h: &History, k: Id) -> Result<Site> {
        Ok(match h.events[k].action {
            Action::Inspect { slot, .. } => f.bindings[slot].token,
            Action::Read { source, .. } | Action::Mention { source, .. } => source.token,
            Action::Write { target, .. } => target.token,
            Action::Complete { call } => match h.events[call].action {
                Action::Call { path, .. } if call > k => path,
                _ => bail!("missing call"),
            },
            _ => bail!("no visible witness for the loan end"),
        })
    }

    fn reference(
        f: &Function,
        h: &History,
        slot: Slot,
        receipt: Id,
        links: &mut Vec<Site>,
    ) -> Result<Claim> {
        let b = &f.bindings[slot];
        let r = h.shared.references.get(&receipt).context("no supplier")?;
        ensure!(r.slot == slot, "wrong reference receipt");
        let target = match r.origin {
            Origin::Parameter(s) => {
                let (Kind::Shared(base) | Kind::Mutable(base)) = &f.bindings[s].ty else {
                    bail!("not a reference input")
                };
                links.push(f.bindings[s].token);
                Referent::External(base.clone())
            }
            Origin::Literal => Referent::Literal,
            Origin::Issue(k) => {
                let Action::Borrow { source, .. } = h.events[k].action else {
                    bail!("no issue")
                };
                let v = &f.bindings[source.slot];
                links.push(v.token);
                Referent::Local(v.label.clone())
            }
        };
        Ok(if matches!(b.ty, Kind::Mutable(_)) {
            Claim::MutableReference(b.label.clone(), target)
        } else {
            Claim::Reference(b.label.clone(), target)
        })
    }

    // Start with the actual carriers at this cut. Walk the writes
    // backwards, replacing each required receipt by its parent until
    // the compiler's original borrow is reached. Keep the operand of
    // each write, including copies, in the selection.
    fn suppliers(
        f: &Function,
        h: &History,
        demands: &[history::Demand],
        links: &mut Vec<Site>,
    ) -> Result<()> {
        let mut needed = BTreeMap::new();
        for d in demands {
            let id = match d.by {
                Holder::Named { receipt, .. } => receipt,
                Holder::Argument { operand, .. } => match h.events[operand].action {
                    Action::Borrow { .. } if operand == d.issue => continue,
                    Action::Read { receipt, .. } | Action::Borrow { receipt, .. } => receipt,
                    _ => bail!("missing saved reference"),
                },
            };
            ensure!(
                needed.insert(id, d.issue).is_none_or(|k| k == d.issue),
                "different origins of one carrier"
            );
        }
        let mut trail = vec![];
        while let Some((id, issue)) = needed.pop_last() {
            let Action::Write {
                target,
                input: Input::From(i),
            } = h.events[id].action
            else {
                bail!("no supplying write")
            };
            ensure!(
                i < id
                    && h.shared
                        .references
                        .get(&id)
                        .is_some_and(|r| r.slot == target.slot && r.origin == Origin::Issue(issue)),
                "wrong supplying write"
            );
            let token = match h.events[i].action {
                Action::Borrow { source, .. } if i == issue => source.token,
                Action::Read {
                    source,
                    receipt,
                    mode: Mode::Copy,
                } if receipt < i => {
                    ensure!(
                        needed.insert(receipt, issue).is_none_or(|k| k == issue),
                        "inconsistent copy"
                    );
                    source.token
                }
                _ => bail!("wrong supplier"),
            };
            trail.push([token, f.bindings[target.slot].token]);
        }
        links.extend(trail.into_iter().rev().flatten());
        Ok(())
    }

    fn gaps(&mut self, file: &File, f: &Function, h: &History, grid: &Grid) -> Result<()> {
        let mut until = BTreeMap::new();
        for (id, e) in h.shared.ends.iter().enumerate() {
            ensure!(until.insert(e.issue, id).is_none(), "two ends on a chain");
        }
        ensure!(
            until.keys().eq(h.shared.loans.keys()),
            "wrong set of releases"
        );
        for (i, gap) in h.gaps.iter().enumerate() {
            // Derive the number of loans from the transitions. Two
            // holders can carry one and one call can hold several.
            let mut open = BTreeMap::<Slot, BTreeSet<Id>>::new();
            for (&issue, loan) in h.shared.loans.range(..gap.cut) {
                let end = &h.shared.ends[until[&issue]];
                let active = match end.point {
                    history::End::Use(u) => gap.cut <= u.after,
                    history::End::Entry { turn, .. } => {
                        let t = &h.turns[turn];
                        gap.cut < t.start || (gap.cut == t.start && gap.first <= t.fork.test.last)
                    }
                };
                if active {
                    open.entry(loan.owner).or_default().insert(issue);
                }
            }
            for (&slot, answer) in gap.active.iter().zip(&gap.slots) {
                let b = &f.bindings[slot];
                let name = b.label.clone();
                let due = open.remove(&slot).unwrap_or_default();
                ensure!(
                    due == answer.demands.iter().map(|d| d.issue).collect(),
                    "incomplete loan set"
                );
                let mut blocked = false;
                let other = answer.hidden_by.map(|s| &f.bindings[s]);
                let hidden = other.map(|v| (b.spelling.clone(), v.label.clone()));
                let mut links = vec![];
                let claim = if let Some(lost) = answer.invalid {
                    let State::Full(receipt) = answer.state else {
                        bail!("empty reference")
                    };
                    let Origin::Issue(issue) = h.shared.references[&receipt].origin else {
                        bail!("expired external reference")
                    };
                    let x = h.shared.loans[&issue].owner;
                    let owner = &f.bindings[x];
                    let Action::Borrow { source, .. } = h.events[issue].action else {
                        bail!("invalid issue")
                    };
                    links.extend([owner.token, source.token]);
                    let (cause, date) = match lost {
                        Loss::Move(k) => {
                            let Action::Read {
                                source,
                                mode: Mode::Move,
                                ..
                            } = h.events[k].action
                            else {
                                bail!("missing move")
                            };
                            ensure!(source.slot == x, "wrong move");
                            links.push(source.token);
                            (Why::Move, h.events[k].row)
                        }
                        Loss::Replace(k) => {
                            // A replacing drop conflicts before the actual
                            // store. They must pay for the same dot.
                            let store = if drops(&owner.ty) {
                                ensure!(
                                    matches!(h.events[k].action, Action::Drop {
                                    value, cause: Cause::Replace(s)
                                } if s == x && value == h.shared.loans[&issue].receipt),
                                    "wrong replaced value"
                                );
                                self.columns[x]
                                    .changes
                                    .iter()
                                    .find(|c| c.destruction == Some(k))
                                    .context("missing replacement dot")?
                                    .order
                            } else {
                                k
                            };
                            let Action::Write { target, .. } = h.events[store].action else {
                                bail!("missing write")
                            };
                            ensure!(h.events[k].row == h.events[store].row, "split replacement");
                            ensure!(target.slot == x, "wrong replacement");
                            links.push(target.token);
                            // Name the written assignment, independently
                            // of the height of its receipt.
                            (Why::Assignment, target.token.first)
                        }
                        Loss::Borrow(k) => {
                            let Action::Borrow { source, access, .. } = h.events[k].action else {
                                bail!("missing borrow");
                            };
                            ensure!(
                                access.kind == BorrowKind::Mutable && source.slot == x,
                                "no exclusive loan"
                            );
                            links.push(source.token);
                            (Why::Borrow, h.events[k].row)
                        }
                        Loss::Activation(call) => {
                            let mut ends=h.shared.ends.iter().filter(|e|e.last().is_some_and(|u|matches!(u.by,Holder::Argument {call:c,..} if c==call)) &&
                                matches!(h.events[e.issue].action,Action::Borrow {source,access,..} if source.slot==x && access.kind==BorrowKind::Reserved));
                            let after = ends
                                .next()
                                .and_then(history::LoanEnd::last)
                                .context("missing activation")?
                                .after;
                            ensure!(
                                ends.next().is_none()
                                    && after < gap.cut
                                    && matches!(h.events[after].action,Action::Complete { call:c } if c==call),
                                "wrong activation"
                            );
                            links.push(Self::last_token(f, h, after)?);
                            (Why::Borrow, h.events[after].row)
                        }
                        Loss::Close(s) => {
                            ensure!(s == x, "wrong end of storage");
                            links.push(end_token(file, owner.scope, "}")?);
                            (Why::End, owner.scope.last)
                        }
                    };
                    Claim::Invalid {
                        name,
                        owner: owner.label.clone(),
                        cause,
                        line: date,
                        hidden,
                    }
                } else if !answer.demands.is_empty() {
                    let mut holders = vec![];
                    let mut restriction = Restriction {
                        replace: answer.assign,
                        ..Default::default()
                    };
                    let mut waiting = BTreeSet::new();
                    let mut latest = None;
                    for d in &answer.demands {
                        let l = &h.shared.loans[&d.issue];
                        let after = until[&d.issue];
                        ensure!(
                            l.owner == slot
                                && answer.state == State::Full(l.receipt)
                                && d.issue < gap.cut
                                && due.contains(&d.issue),
                            "wrong outstanding obligation"
                        );
                        let Action::Borrow { access, .. } = h.events[d.issue].action else {
                            bail!("not a loan")
                        };
                        if !holders.is_empty() || restriction.mutable.is_some() {
                            ensure!(access.through == restriction.through, "mixed targets");
                        }
                        restriction.through = access.through;
                        let label = match d.by {
                            Holder::Named { slot: s, receipt } => {
                                let index = gap
                                    .active
                                    .binary_search(&s)
                                    .map_err(|_| anyhow::anyhow!("missing holder"))?;
                                ensure!(
                                    gap.slots[index].state == State::Full(receipt)
                                        && h.shared.references[&receipt].origin
                                            == Origin::Issue(d.issue),
                                    "wrong holder at gap"
                                );
                                let v = &f.bindings[s];
                                links.push(v.token);
                                v.label.clone()
                            }
                            Holder::Argument { operand, call } => {
                                ensure!(
                                    operand < gap.cut && gap.cut < call,
                                    "argument outside call"
                                );
                                links.push(
                                    self.held
                                        .get(&(call, d.issue))
                                        .and_then(|v| {
                                            v.iter().find_map(|&(id, site)| {
                                                (id == operand).then_some(site)
                                            })
                                        })
                                        .context("missing saved operand")?,
                                );
                                let (name, path) = &self.calls[&call];
                                links.push(*path);
                                if !waiting.insert(call) {
                                    latest = latest.max(Some(after));
                                    continue;
                                }
                                name.clone()
                            }
                        };
                        if access.kind == BorrowKind::Shared {
                            holders.push(label);
                        } else {
                            ensure!(
                                restriction.mutable.replace((label, access.kind)).is_none(),
                                "two mutable loans"
                            );
                            blocked = access.kind == BorrowKind::Mutable;
                        }
                        latest = latest.max(Some(after));
                    }
                    let last = &h.shared.ends[latest.context("missing last demand")?];
                    let (site, date) = match last.point {
                        history::End::Use(u) => {
                            (Self::last_token(f, h, u.after)?, h.events[u.after].row)
                        }
                        history::End::Entry { turn, .. } => {
                            let t = &h.turns[turn];
                            let site = arm_label(file, grid, &t.fork, t.arm)?.1;
                            let date = t.fork.arms[t.arm]
                                .body
                                .map_or(t.fork.test.last, |body| body.first);
                            (site, date)
                        }
                    };
                    if other.is_none() {
                        links.push(site);
                    }
                    Self::suppliers(f, h, &answer.demands, &mut links)?;
                    ensure!(!blocked || holders.is_empty(), "incompatible loans");
                    Claim::Borrowed {
                        restriction,
                        owner: name,
                        holders,
                        several: due.len() > 1,
                        until: vec![date],
                        hidden,
                    }
                } else if let Some(current) = other {
                    let value = match answer.state {
                        State::Moved(i) => Hidden::Moved(h.events[i].row),
                        State::Full(_) => Hidden::Full,
                        State::Empty => Hidden::Empty,
                    };
                    Claim::Shadow {
                        name,
                        value,
                        spelling: b.spelling.clone(),
                        by: current.label.clone(),
                    }
                } else {
                    match answer.state {
                        State::Empty => Claim::Empty(name),
                        State::Moved(id) => Claim::Lost {
                            name,
                            line: h.events[id].row,
                            mutable: b.mutable,
                        },
                        State::Full(receipt) if reference(&b.ty) => {
                            Self::reference(f, h, slot, receipt, &mut links)?
                        }
                        State::Full(_) => Claim::Full(name, b.ty.clone()),
                    }
                };
                let state = match (answer.read, answer.exclusive) {
                    (false, false)
                        if other.is_some()
                            && matches!(answer.state, State::Full(_))
                            && answer.invalid.is_none()
                            && !blocked =>
                    {
                        Access::Hidden
                    }
                    (true, true) => Access::ReadWrite,
                    (true, false) => Access::Read,
                    _ => Access::None,
                };
                let mut word =
                    Sentence::at(Fact::Gap(i, slot), claim, b.token).to(other.map(|v| v.token));
                for site in links {
                    word = word.to(Some(site));
                }
                self.columns[slot].intervals.push(Interval {
                    first: gap.first,
                    last: gap.last,
                    state,
                    word,
                });
            }
            ensure!(open.is_empty(), "loan without a live owner");
        }
        Ok(())
    }

    // Separate trace identity for each release, even when the final
    // obligation and several other events share a line.
    fn releases(
        &mut self,
        file: &File,
        member: &Member<'_>,
        h: &History,
        grid: &Grid,
    ) -> Result<()> {
        let f = member.f;
        if h.shared.ends.is_empty() {
            return Ok(());
        }
        let mut joined = BTreeSet::new();
        let mut due = BTreeSet::new();
        let mut ends = h.shared.ends.iter().peekable();
        let mut prev = None;
        for (id, end) in h.shared.ends.iter().enumerate() {
            let k = end.issue;
            let point = completion(h, end);
            ensure!(
                (k, usize::MAX) < point && prev.is_none_or(|p| p < (point, k)),
                "wrong order of loan ends"
            );
            prev = Some((point, k));
            // Charge every end at this position, including simultaneous
            // ones, before asking which of the issues so far remain.
            while let Some(e) = ends.next_if(|e| completion(h, e) <= point) {
                ensure!(due.insert(e.issue), "duplicate end");
            }
            let owner = h.shared.loans[&k].owner;
            let still = h.shared.loans.range(..=point.0).any(|(&i, loan)| {
                loan.owner == owner && (i, usize::MAX) <= point && !due.contains(&i)
            });
            let Action::Borrow { source, access, .. } = h.events[k].action else {
                bail!("issue")
            };
            ensure!(source.slot == owner, "wrong release owner");
            if access.kind == BorrowKind::Reserved && !access.through {
                self.reservation(f, h, k, owner, point.0)?;
            }
            let label = f.bindings[owner].label.clone();
            let mut sign = vec![];
            let (row, word, from) = match &end.point {
                history::End::Entry { turn, departed } => {
                    let t = &h.turns[*turn];
                    let site = arm_label(file, grid, &t.fork, t.arm)?.1;
                    let row = t.fork.arms[t.arm]
                        .body
                        .map_or(t.fork.test.last, |s| s.first);
                    let from = departed.first().context("no departing name")?.slot;
                    let mut names = Vec::new();
                    let mut related = Vec::new();
                    ensure!(
                        departed.windows(2).all(|p| p[0].slot < p[1].slot),
                        "order of departing names"
                    );
                    for r in departed {
                        let reference = h
                            .shared
                            .references
                            .get(&r.receipt)
                            .context("no departing reference")?;
                        ensure!(
                            access.kind == BorrowKind::Shared
                                && reference.slot == r.slot
                                && reference.origin == Origin::Issue(k)
                                && r.receipt < t.start
                                && !r.uses.is_empty()
                                && r.uses.windows(2).all(|pair| pair[0].start < pair[1].start),
                            "wrong entrance end"
                        );
                        let var = &f.bindings[r.slot];
                        names.push(var.label.clone());
                        related.push(var.token);
                        related.extend_from_slice(&r.uses);
                    }
                    let claim = Claim::Away {
                        owner: label,
                        names,
                        still,
                    };
                    let mut word =
                        Sentence::at(Fact::Release(id), claim, site).to(Some(source.token));
                    for link in related {
                        word = word.to(Some(link));
                    }
                    let sender = &mut self.columns[from];
                    sender.add(t.start, row, word.clone(), sender.full);
                    (row, word, Some(Subject::Slot(from)))
                }
                history::End::Use(l) => {
                    let last = Self::last_token(f, h, l.after)?;
                    let row = h.events[l.after].row;
                    let (word, from) = match l.by {
                        Holder::Named { slot: s, receipt } => {
                            ensure!(
                                h.shared.references[&receipt].slot == s
                                    && h.shared.references[&receipt].origin == Origin::Issue(k),
                                "bad release endpoints"
                            );
                            let claim = Claim::Release {
                                on_way: member.reads_through[s] > row,
                                still,
                                last: f.bindings[s].label.clone(),
                                line: row,
                                owner: label,
                            };
                            let word =
                                Sentence::at(Fact::Release(id), claim, last).to(Some(source.token));
                            let sender = &mut self.columns[s];
                            sender.add(l.after, row, word.clone(), sender.full);
                            (word, Some(Subject::Slot(s)))
                        }
                        Holder::Argument { operand, call } => {
                            ensure!(
                                matches!(h.events[l.after].action,Action::Complete{call:c} if c==call),
                                "wrong call end"
                            );
                            let (name, path) = &self.calls[&call];
                            let claim = Claim::Returned {
                                access,
                                still,
                                call: name.clone(),
                                owner: label,
                            };
                            let mut word =
                                Sentence::at(Fact::Release(id), claim, last).to(Some(source.token));
                            let Action::Call { args, .. } = &h.events[call].action else {
                                bail!("caller")
                            };
                            let saved = self.held.get(&(call, k)).context("no holding argument")?;
                            for &(_, site) in saved {
                                word = word.to(Some(site));
                            }
                            ensure!(
                                saved.last().map(|p| p.0) == Some(operand),
                                "last saved operand"
                            );
                            if k == operand {
                                ensure!(k < l.after, "return before argument");
                                let between = k + 1..=l.after;
                                // The operands themselves must account for every
                                // event from this issue up to completion. Even a
                                // calculation without a mark breaks the sequence.
                                let inputs = args.iter().filter_map(|arg| match *arg {
                                    Input::From(i) if i >= k => Some(i),
                                    _ => None,
                                });
                                if (access.kind == BorrowKind::Shared || k == l.after - 1)
                                    && inputs.eq(k..l.after)
                                    && h.events[k..l.after].iter().all(|e| {
                                        e.row == row
                                            && matches!(
                                                e.action,
                                                Action::Borrow { .. }
                                                    | Action::Read {
                                                        mode: Mode::Copy,
                                                        ..
                                                    }
                                            )
                                    })
                                    && !h.closes.iter().any(|c| between.contains(&c.cut))
                                    && !h.gaps.iter().any(|g| between.contains(&g.cut))
                                {
                                    let both = Fact::Direct(k, id);
                                    let tr =
                                        self.transfers.get_mut(&k).context("no direct argument")?;
                                    ensure!(tr.to == Subject::Call(call), "wrong direct argument");
                                    let dot = self.columns[owner]
                                        .changes
                                        .iter_mut()
                                        .find(|d| d.order == k)
                                        .context("no borrow dot")?;
                                    for word in [&mut tr.word, &mut dot.words[0]] {
                                        if let Claim::CallBorrow {
                                            still: r, joined, ..
                                        } = &mut word.claim
                                        {
                                            *r = still;
                                            *joined = true;
                                        } else {
                                            bail!("missing direct borrow");
                                        }
                                        word.fact = both;
                                    }
                                    joined.insert(id);
                                    continue;
                                }
                            }
                            if k == operand && access.kind == BorrowKind::Shared {
                                (word, None)
                            } else {
                                sign.push(Sentence::at(
                                    Fact::Function(call),
                                    Claim::Function(name.clone()),
                                    *path,
                                ));
                                (word, Some(Subject::Call(call)))
                            }
                        }
                    };
                    (row, word, from)
                }
            };
            let x = &mut self.columns[owner];
            x.add(point.0, row, word.clone(), x.full);
            if let Some(from) = from {
                self.transfers.insert(
                    h.events.len() + id,
                    Transfer {
                        row,
                        from,
                        to: Subject::Slot(owner),
                        moves: false,
                        word,
                        sign,
                    },
                );
            }
        }
        // Geometry checks joined loans through the height of the
        // last argument. Other loans restrict the whole stroke.
        for (id, l) in h.shared.ends.iter().enumerate() {
            if joined.contains(&id) {
                continue;
            }
            let k = l.issue;
            let owner = h.shared.loans[&k].owner;
            for mark in &mut self.columns[owner].changes {
                // When multiple loans end at one return, only the
                // final end dot can restore write access.
                let (point, rank) = position(h, mark);
                if (k, usize::MAX) <= point && (point, rank) < (completion(h, l), Some(id)) {
                    ensure!(
                        matches!(mark.after, Some(Access::Read | Access::ReadWrite)),
                        "move during a borrow"
                    );
                    mark.after = Some(
                        if matches!(h.events[k].action,Action::Borrow {access,..} if access.kind==BorrowKind::Mutable)
                        {
                            Access::None
                        } else {
                            Access::Read
                        },
                    );
                }
            }
        }
        Ok(())
    }

    // In an explicit return the operand can have grouping of its own.
    fn return_end(file: &File, mut s: Site) -> Result<Option<usize>> {
        let text = fragment(file, s).context("last statement")?;
        let mut at = 0;
        for token in tokenize(text, FrontmatterAllowed::No) {
            let start = at;
            at += token.len as usize;
            match token.kind {
                K::OpenParen | K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => (),
                K::Ident if &text[start..at] == "return" => {
                    ensure!(text.ends_with(';'), "missing semicolon");
                    s.end -= 1;
                    return Ok(Some(end_row(file, s, s.start + start)?));
                }
                _ => return Ok(None),
            }
        }
        Ok(None)
    }

    // Compare each dot with the place in the source where its change
    // happens. Follow the required states down the column. An equal
    // state on both sides is true in between, whatever its reason.
    fn settle(&mut self, file: &File, f: &Function, h: &History) -> Result<()> {
        let finish = |token: Site| {
            h.closes
                .iter()
                .flat_map(|c| &c.statements)
                .filter(|s| (s.start..s.end).contains(&token.start))
                .max_by_key(|s| s.start)
                .map(|s| s.last)
                .context("assignment outside a statement")
        };
        // The borrow checker skips a statement after a return.
        let body = h.closes.iter().find(|c| c.outer).context("no body")?;
        let end = match body.statements.last() {
            Some(&s) => Self::return_end(file, s)?,
            None => None,
        };
        ensure!(end == f.body.return_end(), "wrong end of return");
        let dead = end.map(|row| (row, body.block.last));
        for (slot, b) in f.bindings.iter().enumerate() {
            let mut rows = Vec::from_iter(dead);
            let mut before = Access::None;
            let mut seen = 0;
            for change in &self.columns[slot].changes {
                // In s = s one dot stands for the move and the store.
                if h.events[seen..change.order].iter().any(|e| {
                    matches!(e.action, Action::Read { source, mode: history::Mode::Move, .. } if source.slot == slot)
                }) {
                    before = Access::None;
                }
                seen = change.order;
                let Some(after) = change.after else { continue };
                // A departure at dispatch is a cut. The next
                // event, if any, has yet to happen.
                if matches!(change.words[0].fact, Fact::Release(k) if matches!(h.shared.ends[k].point,history::End::Entry{..}))
                {
                    before = after;
                    continue;
                }
                match h.events[change.order].action {
                    Action::Enter { .. } => rows.push((change.row, b.scope.first)),
                    Action::Write { target, .. } if target.slot == slot => {
                        if matches!(before, Access::None | Access::Waiting) {
                            rows.push((change.row, finish(target.token)?));
                        }
                    }
                    // The end of a loan by an assignment or an initializer.
                    Action::Write { target, .. } if b.mutable => {
                        rows.push((change.row, finish(target.token)?));
                    }
                    Action::Inspect { slot: by, .. } if b.mutable && by != slot => {
                        rows.push((change.row, f.bindings[by].declared.last));
                    }
                    _ => (),
                }
                before = after;
            }
            for e in &h.events {
                if let Action::Borrow { source, .. } = e.action {
                    if source.slot == slot && b.mutable {
                        rows.push((source.token.first, e.row));
                    }
                }
            }
            for r in h.shared.references.values().filter(|r| r.slot == slot) {
                if let Some(Loss::Replace(k)) = r.lost {
                    let store = self
                        .columns
                        .iter()
                        .flat_map(|c| &c.changes)
                        .find(|c| c.destruction == Some(k) || c.order == k)
                        .context("missing replacement")?;
                    let Action::Write { target, .. } = h.events[store.order].action else {
                        bail!("replacement without a write")
                    };
                    rows.push((store.row, finish(target.token)?));
                }
            }
            self.columns[slot].unsettled = rows;
        }
        Ok(())
    }

    fn calculated(h: &History, k: Id, by: Id, seen: &mut BTreeSet<Id>) -> Result<(Kind, Site)> {
        ensure!(
            k < by && seen.insert(k),
            "missing or repeated numerical input"
        );
        let Action::Compute {
            site, ref result, ..
        } = h.events[k].action
        else {
            bail!("missing producer")
        };
        Ok((result.clone(), site))
    }

    pub fn derive(
        file: &File,
        member: &Member<'_>,
        h: &History,
        grid: &Grid,
        places: &[ResultPlace],
        tests: &[Tested],
        mut literal: Option<Site>,
    ) -> Result<Self> {
        use Action::*;
        let mut c = Self::default();
        let f = member.f;
        c.declarations(file, f)?;
        c.columns.extend(
            places
                .iter()
                .filter(|r| r.slot >= f.bindings.len())
                .enumerate()
                .map(|(i, r)| r.column(f, i)),
        );
        for (i, subject) in tests.iter().filter(|t| t.slot.is_some()).enumerate() {
            ensure!(
                subject.slot == Some(c.columns.len()),
                "wrong result numbering"
            );
            c.columns.push(subject.column(i));
        }
        let mut dropped_tests = BTreeSet::new();
        c.constructions(file, f, h)?;
        c.arguments(h)?;
        let mut discards = f.discards.iter();
        let mut seen = BTreeSet::new();
        let mut replacement: Option<(Slot, Id)> = None;
        let mut exit = vec![None; f.bindings.len()];
        for (i, e) in h.events.iter().enumerate() {
            let row = e.row;
            if let Some(leaf) = e.arm_value {
                // Through a choice the supplier can precede both
                // a closing group and destruction of arm locals.
                let input = match &e.action {
                    Write { input, .. } | Save { input, .. } | Return { input } => input,
                    _ => bail!("unexpected arm value"),
                };
                let date = match input {
                    Input::Constant => literals::result(file, leaf)?.first,
                    Input::From(k) | Input::Computed(k) => {
                        ensure!(*k < i, "later arm supplier");
                        h.events[*k].row
                    }
                };
                ensure!(date == row, "wrong arm value date");
            }
            match &e.action {
                Enter { slot } => {
                    let b = &f.bindings[*slot];
                    let word = Sentence::event(
                        i,
                        Claim::Parameter(b.label.clone(), b.ty.clone()),
                        b.token,
                    );
                    let col = &mut c.columns[*slot];
                    col.add(i, row, word.clone(), col.full);
                    c.transfers.insert(
                        i,
                        Transfer {
                            row,
                            from: Subject::Caller,
                            to: Subject::Slot(*slot),
                            moves: takes(&b.ty),
                            word,
                            sign: vec![],
                        },
                    );
                }
                Empty { slot } => {
                    let b = &f.bindings[*slot];
                    c.columns[*slot].add(
                        i,
                        row,
                        Sentence::event(i, Claim::Empty(b.label.clone()), b.token),
                        Access::None,
                    );
                }
                Compute { args, kind, .. } => {
                    for (pos, arg) in args.iter().enumerate() {
                        let supplied = match *arg {
                            Input::Constant => continue,
                            Input::Computed(k) => Self::calculated(h, k, i, &mut seen)?.0,
                            Input::From(k) => {
                                ensure!(k < i && seen.insert(k), "operator used an operand twice");
                                match h.events[k].action {
                                    Read {
                                        source,
                                        mode: Mode::Copy,
                                        ..
                                    } => f.bindings[source.slot].ty.clone(),
                                    Read {
                                        source,
                                        mode: Mode::Update,
                                        ..
                                    } => {
                                        ensure!(
                                            pos == 0
                                                && k + 1 == i
                                                && matches!(h.events.get(i+1).map(|e|&e.action),
                                            Some(Write{target,input:Input::Computed(id)}) if *id==i && *target==source),
                                            "compound target changed"
                                        );
                                        f.bindings[source.slot].ty.clone()
                                    }
                                    Call { ref result, .. } => result.clone(),
                                    _ => bail!("invalid arithmetic input"),
                                }
                            }
                        };
                        ensure!(
                            supplied == *kind
                                && supplied != Kind::Value(Ground::Unit)
                                && scalar(&supplied),
                            "wrong operand type"
                        );
                    }
                }
                Call { args, path, .. } => {
                    c.calls.insert(
                        i,
                        (spelling(fragment(file, *path).context("call path")?), *path),
                    );
                    for arg in args {
                        if let Input::From(k) = arg {
                            if matches!(h.events[*k].action, Save { .. }) {
                                results::argument(&mut c, h, *k, i, &mut seen)?;
                            } else {
                                c.use_input(h, *k, Destination::Argument(i), &mut seen)?;
                            }
                        } else if let Input::Computed(k) = arg {
                            Self::calculated(h, *k, i, &mut seen)?;
                        }
                    }
                }
                Build { .. } => c.fields(h, i, &mut seen)?,
                Save { choice, .. } => {
                    // Argument operands are checked when the call
                    // consumes them. No unconsumed Save is permitted.
                    if let Some(place) = results::find(places, *choice) {
                        place.receive(&mut c, h, i, &mut seen)?;
                    }
                }
                Write { target, input } => {
                    let slot = target.slot;
                    let dropped = if let Some((s, j)) = replacement.take() {
                        let tuple = j + 2 == i
                            && matches!(input,Input::From(k) if *k==j+1)
                            && matches!(&h.events[j+1].action,Build{shape,..} if shape.constructor==history::Constructor::Tuple);
                        ensure!(
                            s == slot && (j + 1 == i || tuple) && h.events[j].row == row,
                            "replacement without store"
                        );
                        Some(j)
                    } else {
                        None
                    };
                    match *input {
                        Input::From(k) => {
                            if let Save { choice, .. } = h.events[k].action {
                                ensure!(seen.insert(k), "reused result");
                                results::find(places, choice)
                                    .context("assignment without result")?
                                    .install(&mut c, h, i, dropped)?;
                            } else {
                                c.use_input(
                                    h,
                                    k,
                                    Destination::Binding(i, *target, dropped),
                                    &mut seen,
                                )?
                            }
                        }
                        Input::Constant | Input::Computed(_) => {
                            let b = &f.bindings[slot];
                            if let Input::Computed(k) = *input {
                                let (ty, site) = Self::calculated(h, k, i, &mut seen)?;
                                ensure!(
                                    ty == b.ty && e.arm_value.is_none_or(|v| v == site),
                                    "wrong calculation recipient"
                                );
                            }
                            let word = Sentence::event(
                                i,
                                Claim::Assigned(b.label.clone(), b.ty.clone()),
                                e.arm_value.unwrap_or(target.token),
                            )
                            .to(Some(target.token));
                            ensure!(dropped.is_none(), "scalar replacement drop");
                            c.columns[slot].install(i, row, word, None);
                        }
                    }
                }
                Unused { value } => {
                    let id = *value;
                    ensure!(id < i && seen.insert(id), "reused discard");
                    let kind = supply(f, h, id)?;
                    ensure!(whole(kind) && !drops(kind), "unaccounted drop");
                    let at = discards.next().context("missing statement")?;
                    ensure!(row == at.last, "wrong end of unused value");
                    let e = &h.events[id];
                    match &e.action {
                        Read { source, mode, .. } => {
                            let col = &mut c.columns[source.slot];
                            let (claim, after) = match mode {
                                Mode::Move if takes(kind) => {
                                    (Claim::UnusedMove(col.label.clone()), Access::None)
                                }
                                Mode::Copy if !takes(kind) => {
                                    (Claim::UnusedCopy(col.label.clone()), col.full)
                                }
                                _ => bail!("wrong unused transfer"),
                            };
                            col.add(id, e.row, Sentence::event(id, claim, source.token), after);
                        }
                        Call { path, .. } => {
                            let word = Sentence::event(
                                id,
                                Claim::UnusedResult(c.calls[&id].0.clone(), kind.clone()),
                                *path,
                            );
                            c.free.insert(
                                id,
                                FreeSign {
                                    call: id,
                                    row: e.row,
                                    consumer: None,
                                    word,
                                },
                            );
                        }
                        Build { .. } => c.unused(h, id)?,
                        _ => bail!("unrecognized unused value"),
                    }
                }
                Drop { value, cause } => match *cause {
                    Cause::Replace(s) => ensure!(
                        drops(&f.bindings[s].ty) && replacement.replace((s, i)).is_none(),
                        "unpaired replacement"
                    ),
                    Cause::Exit(s) => {
                        ensure!(exit[s].replace((i, *value)).is_none(), "repeated exit")
                    }
                    Cause::Test { turn, .. } => {
                        ensure!(dropped_tests.insert(turn), "duplicate temporary drop")
                    }
                    Cause::Discard => {
                        let s = c.columns.len();
                        let n = s + 1 - f.bindings.len();
                        let kind = supply(f, h, *value)?;
                        ensure!(drops(kind), "drop without glue");
                        c.columns.push(Column {
                            kind: kind.clone(),
                            label: speech::temporary(kind, n),
                            title: vec![],
                            scope: None,
                            shadows: vec![],
                            unsettled: vec![(0, usize::MAX)],
                            changes: vec![],
                            intervals: vec![],
                            full: Access::Read,
                        });
                        c.use_input(h, *value, Destination::Discard(s), &mut seen)?;
                        let stmt = discards.next().context("missing statement")?;
                        let token = end_token(file, *stmt, ";")?;
                        let word = Sentence::event(i, Claim::TemporaryEnd(kind.clone(), n), token);
                        c.columns[s].close(i, row, word, Some(i));
                    }
                },
                Return {
                    input: Input::From(k),
                } => c.use_input(h, *k, Destination::Return, &mut seen)?,
                Return { input } => {
                    let token = match *input {
                        Input::Computed(k) => {
                            let (ty, site) = Self::calculated(h, k, i, &mut seen)?;
                            ensure!(
                                ty == f.result
                                    && e.arm_value.or_else(|| f.body.result().map(|v| v.site))
                                        == Some(site),
                                "calculated return"
                            );
                            site
                        }
                        Input::Constant => {
                            let at = literal.take().context("missing return operand")?;
                            let link = literals::result(file, at)?;
                            ensure!(link.first == row, "literal return date");
                            if let Some(site) = e.arm_value {
                                ensure!(
                                    literals::result(file, site)? == link,
                                    "wrong literal in chosen arm"
                                );
                                site
                            } else {
                                link
                            }
                        }
                        Input::From(_) => unreachable!(),
                    };
                    c.transfers.insert(
                        i,
                        Transfer {
                            row,
                            from: Subject::Literal,
                            to: Subject::Caller,
                            moves: false,
                            word: Sentence::event(i, Claim::Return(f.result.clone()), token),
                            sign: vec![],
                        },
                    );
                }
                Mention {
                    source,
                    pattern,
                    receipt,
                } => {
                    ensure!(
                        source.token.first == row
                            && source.token.end <= pattern.start
                            && file.snippet(*pattern) == "_",
                        "missing wildcard"
                    );
                    let col = &mut c.columns[source.slot];
                    let claim = Claim::Mention {
                        name: col.label.clone(),
                        reference: reference(&col.kind),
                    };
                    let word = Sentence::event(i, claim, source.token).to(Some(*pattern));
                    let after = if receipt.is_none() {
                        Access::None
                    } else {
                        col.full
                    };
                    col.add(i, row, word, after);
                }
                Inspect { .. } | Complete { .. } => {}
                Read { .. } | Borrow { .. } => {} // charged to the consumer, if any
            }
        }
        ensure!(
            literal.is_none() && replacement.is_none() && discards.next().is_none(),
            "unused destructor"
        );
        // A test consumes its operand, including a direct read which
        // would otherwise look like an unused copy.
        for (n, turn) in h.turns.iter().enumerate() {
            match turn.input {
                Input::From(k) => {
                    ensure!(k < turn.start && seen.insert(k), "reused test value");
                    match &h.events[k].action {
                        Read { source, mode, .. } => {
                            let kind = &f.bindings[source.slot].ty;
                            let tag = matches!(
                                turn.fork.arms.first().map(|a| a.label),
                                Some(
                                    Label::Case {
                                        selector: Selector::Variant(_),
                                        ..
                                    } | Label::Let {
                                        selector: Selector::Variant(_),
                                        ..
                                    }
                                )
                            );
                            ensure!(
                                if tag {
                                    *mode == Mode::Discriminant && whole(kind)
                                } else {
                                    *mode == Mode::Copy && !whole(kind) && !takes(kind)
                                },
                                "wrong kind of test read"
                            );
                            let col = &mut c.columns[source.slot];
                            let claim = Claim::Test(col.label.clone());
                            col.add(
                                k,
                                h.events[k].row,
                                Sentence::event(k, claim, source.token),
                                col.full,
                            );
                        }
                        Call { result, .. } if !scalar(result) => {
                            ensure!(
                                dropped_tests.remove(&n) == drops(result),
                                "wrong drop for a variant test"
                            );
                            let subject = tests
                                .iter()
                                .find(|a| a.choice == turn.fork.extent)
                                .context("missing test column")?;
                            subject.require(&mut c, h, file, grid, n)?;
                        }
                        Call { .. } => {}
                        _ => bail!("invalid test"),
                    }
                }
                Input::Computed(k) => {
                    Self::calculated(h, k, turn.start, &mut seen)?;
                }
                Input::Constant => {}
            }
        }
        ensure!(dropped_tests.is_empty(), "unexpected temporary drop");
        for (id, e) in h
            .events
            .iter()
            .enumerate()
            .filter(|(i, _)| !seen.contains(i))
        {
            match &e.action {
                Read {
                    source,
                    mode: Mode::Copy,
                    ..
                } => {
                    let b = &f.bindings[source.slot];
                    ensure!(
                        scalar(&b.ty) || matches!(b.ty, Kind::Shared(_)),
                        "missing whole discard"
                    );
                    let copy = Claim::UnusedCopy(b.label.clone());
                    let col = &mut c.columns[source.slot];
                    col.add(id, e.row, Sentence::event(id, copy, source.token), col.full);
                }
                Borrow { .. } => bail!("borrow without a consumer"),
                Read { .. } => bail!("move without a consumer"),
                Build { .. } => bail!("construction without a consumer"),
                Save { .. } => bail!("result without a consumer"),
                Call { result, .. } if !scalar(result) => bail!("result without a consumer"),
                _ => {}
            }
        }
        c.releases(file, member, h, grid)?;
        c.gaps(file, f, h, grid)?;
        for end in &h.closes {
            let brace = end_token(file, end.block, "}")?;
            for &s in &end.slots {
                let b = &f.bindings[s];
                ensure!(b.scope == end.block, "wrong closing brace");
                let (why, destruction) = match (h.exit[s], exit[s]) {
                    (State::Moved(id), None) => (Exit::Moved(h.events[id].row), None),
                    (State::Full(k), Some((id, value))) if drops(&b.ty) && k == value => {
                        (Exit::Dropped, Some(id))
                    }
                    (State::Empty, None) => (Exit::Plain, None),
                    (State::Full(_), None) if !drops(&b.ty) => (Exit::Plain, None),
                    _ => bail!("wrong exit destruction"),
                };
                let word = Sentence::at(
                    Fact::End(s),
                    Claim::Leaves(b.label.clone(), b.ty.clone(), why),
                    brace,
                );
                c.columns[s].close(end.cut, b.scope.last, word, destruction);
            }
        }
        for col in &mut c.columns {
            col.changes.sort_by_key(|change| position(h, change));
            // A name used in an earlier operand may be paid for only
            // at its call. Verify emptiness in actual event order.
            for (i, ch) in col.changes.iter().enumerate() {
                if ch.after == Some(Access::Waiting) {
                    let empty = if col.result() {
                        i == 0
                    } else {
                        i > 0 && col.changes[i - 1].after == Some(Access::None)
                    };
                    ensure!(empty, "result needs an empty column");
                }
            }
        }
        c.settle(file, f, h)?;
        Ok(c)
    }
}
