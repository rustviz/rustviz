//! Obligations, computed from consumers. A write, argument, return
//! or discard names the exact value it consumes. Look up its producer
//! there. In particular a delayed argument never reads the slot again.
//! This pass uses no x or y coordinates and no proposed sign or dot.
mod basis;
pub(super) use basis::Facts;
mod construction;
mod excerpt;
mod indirect;
mod literals;
mod loans;
mod parts;
mod statements;

use super::super::{
    history::{Action, Cause, Holder, Input, Loss, Mode, Origin, State},
    words::{
        BorrowKind, Change as Why, Exit, Ground, Hidden, Pointee, ReadFor, Referent, Restriction,
        To, Transfer as Behaviour, WriteFrom,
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
    pub full: Access,
}

impl Column {
    fn add(&mut self, order: Id, row: usize, word: Sentence, after: Access) {
        self.changes.push(Change {
            order,
            row,
            words: vec![word],
            destruction: None,
            after: Some(after),
        });
    }

    fn install(&mut self, order: Id, row: usize, word: Sentence, drop: Option<(Id, Sentence)>) {
        let mut words = vec![];
        let destruction = drop.map(|(id, old)| {
            words.push(old);
            id
        });
        words.push(word);
        self.changes.push(Change {
            order,
            row,
            words,
            destruction,
            after: Some(self.full),
        });
    }

    fn close(&mut self, order: Id, row: usize, words: Vec<Sentence>, destruction: Option<Id>) {
        self.changes.push(Change {
            order,
            row,
            words,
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

#[derive(Default)]
pub(super) struct Contract {
    pub places: crate::steps::groups::Groups,
    replacing: BTreeMap<Id, Vec<String>>,
    pub columns: Vec<Column>,
    pub omitted: BTreeSet<Slot>,
    pub requests: Vec<(usize, bool)>,
    pub transfers: BTreeMap<Id, Transfer>,
    // History end index -> position among releases on the page.
    pub release_rank: Vec<usize>,
    pub free: BTreeMap<Id, (usize, Option<Id>, Sentence)>,
    pub calls: BTreeMap<Id, (String, Site)>,
    pub builds: BTreeMap<Id, Diamond>,
    pub loose: BTreeMap<Fact, (Subject, usize, Sentence)>,
    pub groups: BTreeMap<Fact, Fact>,
    fresh: BTreeMap<Id, (Id, written::Place)>,
    // Exact exceptions derived from the field text and its operand.
    pub direct_literals: BTreeSet<(Id, usize)>,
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

fn reference(ty: &Kind) -> bool {
    matches!(ty, Kind::Shared(_) | Kind::Mutable(_))
}

// Even a Copy ADT or a pair with no drop glue has an identifiable
// result. The consumer decides whether the delivery needs an arrow,
// a joined sign, or a separate end.
fn whole(ty: &Kind) -> bool {
    matches!(ty, Kind::Value(Ground::String | Ground::Whole(_)))
}

fn supply<'a>(f: &'a Function, events: &'a [history::Event], id: Id) -> Result<&'a Kind> {
    Ok(match &events.get(id).context("unknown producer")?.action {
        Action::Read { source, field, .. } => field
            .as_ref()
            .map_or(&f.bindings[source.slot].ty, |s| &s.ty),
        Action::Call { result, .. }
        | Action::Build { result, .. }
        | Action::Load { result, .. } => result,
        _ => bail!("missing value producer"),
    })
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

// Only the final run of names shares the sink's date. Recover
// these positions once for both the budget and the event check.
pub(super) fn format_sites(
    args: &[written::FormatInput],
    end: Site,
) -> impl Iterator<Item = (&written::FormatInput, Site)> {
    use written::FormatInput::*;
    let trailing = args
        .iter()
        .rev()
        .take_while(|x| matches!(x, Address { .. }))
        .count();
    args.iter().enumerate().map(move |(i, input)| {
        let site = match input {
            Address { .. } if i >= args.len() - trailing => end,
            Address { source, .. } => source.token,
            Scalar(x) => x.site,
        };
        (input, site)
    })
}

// A directly forwarded or unkept call result can be silent only for
// these primitive types. In particular a reference carries a loan even
// if it has no drop glue. Don't ask the artist whether a sign was owed.
pub(super) fn scalar(ty: &Kind) -> bool {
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
enum Destination {
    Argument(Id),
    Discard(Slot),
    Binding(Id, written::Place, Option<Id>),
    Return,
}

impl Contract {
    pub fn name(&self, p: Subject) -> &str {
        match p {
            Subject::Slot(s) => &self.columns[s].label,
            Subject::Call(i) => &self.calls[&i].0,
            Subject::Build(i, _) => &self.builds[&i].label,
            Subject::Caller => "caller",
            Subject::Literal => "literal",
        }
    }

    // Check a delayed pointer from the destination backwards.
    // A direct initialization has neither this close before it
    // nor an outer private mutable reborrow at the same cut.
    fn block_input(
        &mut self,
        file: &File,
        f: &Function,
        h: &Facts<'_>,
        write: Id,
        k: Id,
    ) -> Result<()> {
        let Action::Write { target, .. } = h.events[write].action else {
            bail!("missing pointer installation")
        };
        let dest = &f.bindings[target.slot];
        let Kind::Mutable(t) = &dest.ty else {
            bail!("nonmutable block result")
        };
        ensure!(
            target.token == dest.token
                && h.shared
                    .forwarded
                    .get(&k)
                    .and_then(|steps| steps.last())
                    .is_some_and(|a| a.cut == write && a.kind == BorrowKind::Mutable),
            "missing final reborrow"
        );
        let (p, loan) = match h.events[k].action {
            Action::Read {
                source,
                mode: Mode::Move,
                ..
            } => (source, None),
            Action::Borrow { source, access, .. } if access.kind == BorrowKind::Mutable => {
                (source, Some(access))
            }
            _ => bail!("wrong mutable reference source"),
        };
        let var = &f.bindings[p.slot];
        let field = h.events[k].action.selection().map(|(_, s)| s);
        let (col, label, ty) = self.operand(p, field);
        if field.is_some() {
            ensure!(
                loan.is_some_and(|a| a.through == reference(&var.ty))
                    && ty == Kind::Value(t.clone()),
                "different borrowed field"
            );
        } else if loan.is_some_and(|a| !a.through) {
            ensure!(var.ty == Kind::Value(t.clone()), "wrong local for borrow");
        } else {
            ensure!(var.ty == dest.ty, "different mutable pointer types");
        }
        let close = h
            .closes
            .iter()
            .filter(|c| {
                c.cut == write
                    && c.block.start > dest.token.end
                    && c.block.start < p.token.start
                    && p.token.end < c.block.end
                    && c.block.end <= dest.declared.end
            })
            .max_by_key(|c| c.block.end)
            .context("missing intervening close")?;
        let at = h.events[k].row;
        ensure!(
            k < write
                && close.block.last == h.events[write].row
                && !h.gaps.iter().any(|g| k < g.cut && g.cut <= write),
            "wrong block receipt date"
        );
        let end = end_token(file, close.block, "}")?;
        let both = |id, claim| {
            Sentence::event(id, claim, p.token)
                .to(field.map(|s| s.token))
                .to(Some(target.token))
                .to(Some(end))
        };
        let sender = &mut self.columns[col];
        let start = both(
            k,
            Claim::OutOfBlock {
                source: label,
                name: dest.label.clone(),
                loan: loan.map(|a| a.named(field.is_some())),
            },
        );
        sender.add(
            k,
            at,
            start,
            if loan.is_some() {
                sender.full
            } else {
                Access::None
            },
        );
        let arrival = both(
            write,
            Claim::FromBlock {
                name: dest.label.clone(),
                line: at,
            },
        );
        self.columns[target.slot].install(write, h.events[write].row, arrival, None);
        Ok(())
    }

    // A consumer already required a transfer for this operand.
    // Its endpoints and row determine whether it can also date
    // a forwarded result or the end of a borrow.
    fn column_input(&self, id: Id, call: Id, row: usize) -> Option<&Transfer> {
        self.transfers.get(&id).filter(|input| {
            matches!(input.from, Subject::Slot(_))
                && input.to == Subject::Call(call)
                && input.row == row
        })
    }

    fn use_input(
        &mut self,
        h: &Facts<'_>,
        id: Id,
        to: Destination,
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
                source,
                ref field,
                ref mode,
                ..
            } => {
                let (col, _, ty) = self.operand(source, field.as_ref());
                let by_move = *mode == Mode::Move;
                ensure!(
                    match mode {
                        Mode::Share => matches!(self.columns[source.slot].kind, Kind::Shared(_)),
                        Mode::Update => false,
                        Mode::Move | Mode::Copy => by_move == takes(&ty),
                    },
                    "wrong read mode"
                );
                (Slot(col), source.token, by_move)
            }
            Action::Borrow {
                source, ref field, ..
            } => (
                Slot(self.places.column(source.subject(field.as_ref()))),
                source.token,
                false,
            ),
            Action::Load {
                source,
                implicit: false,
                ref field,
                ..
            } => (
                Slot(self.places.column(source.subject(field.as_ref()))),
                source.token,
                false,
            ),
            Action::Call {
                path, ref result, ..
            } => (Call(id), path, takes(result)),
            _ => bail!("invalid operand"),
        };
        let written = match to {
            Destination::Binding(i, ..) => h.events[i].action.destination_field(),
            _ => None,
        };
        let (dest, token) = match to {
            Destination::Argument(i) => (Call(i), Some(self.calls[&i].1)),
            Destination::Discard(s) => (Slot(s), None),
            Destination::Binding(_, p, _) => {
                (Slot(self.places.column(p.subject(written))), Some(p.token))
            }
            Destination::Return => (Caller, None),
        };
        let name = match to {
            Destination::Binding(_, p, _) => self.operand(p, written).1,
            _ => self.name(dest).to_owned(),
        };
        let target = if dest == Caller {
            To::Caller
        } else {
            To::Named(name.clone())
        };
        let selection = e.action.selection();
        let field = selection.map(|(_, s)| s);
        let who = match selection {
            Some((p, s)) => self.operand(p, Some(s)).1,
            None => self.name(from).to_owned(),
        };
        let indirect = match to {
            Destination::Binding(write, place, drop) => {
                if matches!(e.action, Action::Load { direct: None, .. })
                    && self.saved(h, id, write, place)?
                {
                    ensure!(drop.is_none(), "destruction of a saved copy");
                    return Ok(());
                }
                h.indirect.get(&write)
            }
            _ => None,
        };
        let source = h.indirect.get(&id);
        let claim = if let Some((p, _)) = indirect {
            let (ty, src) = match (&e.action, from) {
                (Action::Load { result, .. }, Slot(_)) => {
                    let (q, _) = source.context("missing indirect source")?;
                    (result.clone(), WriteFrom::Through(q.clone()))
                }
                (Action::Call { result, .. }, Call(_)) => (result.clone(), WriteFrom::Call(who)),
                (Action::Read { .. }, Slot(s)) => (
                    field.map_or(&self.columns[s].kind, |f| &f.ty).clone(),
                    WriteFrom::Binding(who),
                ),
                _ => bail!("unsupported indirect input"),
            };
            ensure!(takes(&ty) == moves, "wrong transfer to pointee");
            Claim::IndirectWrite(p.clone(), ty, src)
        } else if let Some((p, _)) = source {
            Claim::IndirectCopy(p.clone(), ReadFor::Transfer(target))
        } else {
            match (from, moves) {
                (Slot(_), true) => Claim::Move(who, target),
                (Slot(_), false) if matches!(e.action, Action::Borrow { .. }) => match dest {
                    Slot(slot) => {
                        let Action::Borrow { access, .. } = e.action else {
                            bail!("missing loan")
                        };
                        let kind = &self.columns[slot].kind;
                        ensure!(
                            reference(kind) && access.kind != BorrowKind::Reserved,
                            "borrow destination"
                        );
                        let weakened =
                            access.kind == BorrowKind::Mutable && matches!(kind, Kind::Shared(_));
                        ensure!(
                            weakened
                                == h.shared.forwarded.get(&id).is_some_and(|v| v
                                    .last()
                                    .is_some_and(|a| a.kind == BorrowKind::Shared)),
                            "wrong reference permission"
                        );
                        Claim::Borrow {
                            access: access.named(field.is_some()),
                            weakened,
                            owner: who,
                            name: self.name(dest).into(),
                        }
                    }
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
                        // A dashed arrow to a call makes a promise
                        // even if no arrow returns. Its own restriction
                        // ends by completion. A parent loan is separate.
                        let end = h
                            .shared
                            .ends
                            .iter()
                            .find(|e| e.issue == id)
                            .context("missing argument end")?;
                        let closes = matches!(end.by, Holder::Storage { .. });
                        ensure!(
                            if closes {
                                end.after + 1 < i
                            } else {
                                end.after + 1 == i
                                    && end.by
                                        == Holder::Argument {
                                            operand: id,
                                            call: i,
                                        }
                            },
                            "argument loan outlives or misses its call"
                        );
                        Claim::CallBorrow {
                            field: field.map(|_| who.clone()),
                            readers: None,
                            closes,
                            weakened: h.shared.forwarded.get(&id).is_some_and(|steps| {
                                steps.iter().any(|s| s.kind == BorrowKind::Shared)
                            }),
                            access: access.named(field.is_some()),
                            joined: false,
                            still: None,
                            owner: selection
                                .map_or(who, |(p, _)| self.columns[p.slot].label.clone()),
                            call: self.name(dest).into(),
                        }
                    }
                    _ => bail!("borrow without receiver"),
                },
                (Slot(s), false)
                    if matches!(
                        e.action,
                        Action::Read {
                            mode: Mode::Share,
                            ..
                        }
                    ) =>
                {
                    if let Some((p, field)) = selection {
                        let Kind::Value(t) = &field.ty else {
                            bail!("field of reference type")
                        };
                        ensure!(
                            matches!(self.columns[p.slot].kind, Kind::Shared(_))
                                && !h.shared.loans.contains_key(&id),
                            "wrong shared projection"
                        );
                        match dest {
                            Slot(q) => {
                                ensure!(
                                    self.columns[q].kind == Kind::Shared(t.clone()),
                                    "changed shared field type"
                                );
                                Claim::Borrow {
                                    access: history::Access::SHARED,
                                    weakened: false,
                                    owner: who,
                                    name: self.name(dest).into(),
                                }
                            }
                            Call(i) => {
                                ensure!(
                                    matches!(&h.events[i].action, Action::Call{args,..} if args.contains(&Input::From(id))),
                                    "wrong field argument"
                                );
                                Claim::CallBorrow {
                                    access: history::Access::SHARED,
                                    readers: None,
                                    field: Some(who),
                                    closes: false,
                                    weakened: false,
                                    joined: false,
                                    still: None,
                                    call: self.name(dest).into(),
                                    owner: self.columns[p.slot].label.clone(),
                                }
                            }
                            _ => bail!("missing shared field destination"),
                        }
                    } else {
                        let shared = &self.columns[s].kind;
                        ensure!(
                            matches!(shared, Kind::Shared(_)),
                            "share of non-shared value"
                        );
                        match dest {
                            Slot(q) => {
                                ensure!(self.columns[q].kind == *shared, "changed shared target");
                                Claim::SameValue(self.name(dest).into(), who)
                            }
                            Call(_) => Claim::Copy(who, target),
                            _ => bail!("missing shared destination"),
                        }
                    }
                }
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
                            _ => Claim::Assigned(name.clone(), result.clone()),
                        }
                    }
                }
                _ => bail!("unexpected producer"),
            }
        };
        let word = Sentence::event(id, claim, origin)
            .to(field.map(|s| s.token))
            .to(token)
            .to(written.map(|s| s.token))
            .to(source.and_then(|p| p.1))
            .to(indirect.and_then(|p| p.1));

        if let (Action::Call { args, .. }, Call(consumer)) = (&e.action, dest) {
            // Only a direct argument read immediately before the
            // return can date both the input and the forwarded value.
            let last = args.iter().find_map(|v| match *v {
                Input::From(k)
                    if k + 1 == id
                        && !h.shared.ends.iter().any(|end| end.after == k)
                        && h.closes
                            .iter()
                            .all(|end| end.slots.is_empty() || end.cut != id)
                        && self.column_input(k, id, row).is_some() =>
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
                self.free.insert(id, (row, Some(consumer), word));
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
                if h.indirect.contains_key(&write) {
                    let col = &mut self.columns[self.places.column(p.subject(written))];
                    col.changes.push(Change {
                        order: write,
                        row,
                        words: vec![word.clone()],
                        destruction: drop,
                        after: Some(col.full),
                    });
                } else {
                    let (col, _, kind) = self.operand(p, written);
                    let old = drop.map(|d| {
                        let claim = match self.replacing.get(&d) {
                            Some(fields) => Claim::ReplacedParts(fields.clone()),
                            None => Claim::Replaced(name, kind),
                        };
                        (
                            d,
                            Sentence::event(d, claim, p.token).to(written.map(|s| s.token)),
                        )
                    });
                    self.columns[col].install(write, row, word.clone(), old);
                }
            }
            Destination::Discard(s) => self.columns[s].add(id, row, word.clone(), Access::Read),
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

    // Recover the assignment that dates both the line and the
    // explanation. A replacing drop must be on this very dot.
    fn assignment(&self, h: &Facts<'_>, k: Id) -> Result<(usize, written::Place, Id)> {
        let cause = h.events.get(k).context("missing cause of loss")?;
        let (place, dropped) = match &cause.action {
            Action::Drop {
                cause: Cause::Replace(slot),
                ..
            } => (history::Subject::root(*slot), true),
            Action::Drop {
                cause: Cause::Field { slot, index },
                ..
            } => (history::Subject::member(*slot, *index), true),
            Action::DropThrough { target, field, .. } => (target.subject(field.as_ref()), true),
            Action::Write { target, .. }
            | Action::WriteField { target, .. }
            | Action::Store { target, .. } => {
                (target.subject(cause.action.destination_field()), false)
            }
            _ => bail!("loss outside an assignment"),
        };
        let dot = self
            .columns
            .get(self.places.column(place))
            .context("missing target")?
            .changes
            .iter()
            .find(|c| {
                if dropped {
                    c.destruction == Some(k)
                } else {
                    c.order == k
                }
            })
            .context("missing assignment dot")?;
        let store = h.events.get(dot.order).context("missing store")?;
        let (Action::Write { target, .. }
        | Action::WriteField { target, .. }
        | Action::Store { target, .. }) = store.action
        else {
            bail!("missing write")
        };
        ensure!(
            target.subject(store.action.destination_field()) == place
                && cause.row == store.row
                && store.row == dot.row,
            "split replacement"
        );
        Ok((dot.row, target, dot.order))
    }

    // In an explicit return the operand can have grouping of its own.
    fn return_end(file: &File, mut s: Site) -> Result<Option<usize>> {
        let (start, token) = leading(file, s)?;
        if token != "return" {
            return Ok(None);
        }
        if fragment(file, s).context("last statement")?.ends_with(';') {
            s.end -= 1;
        }
        Ok(Some(end_row(file, s, start)?))
    }

    // Compare each dot with the place in the source where its change
    // happens. Follow the required states down the column. An equal
    // state on both sides is true in between, whatever its reason.
    fn settle(&mut self, file: &File, f: &Function, h: &Facts<'_>) -> Result<()> {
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
            for r in h.shared.references.values().filter(|r| r.slot == slot) {
                match r.lost {
                    Some(Loss::SharedBorrow(k)) => {
                        let Action::Borrow { source, .. } = h.events[k].action else {
                            bail!("missing shared address")
                        };
                        let column = self.places.column(h.shared.loans[&k].place());
                        let dot = self.columns[column]
                            .changes
                            .iter()
                            .find(|c| c.order == k)
                            .context("missing shared borrow dot")?;
                        rows.push((source.token.first, dot.row));
                    }
                    Some(Loss::Replace(k) | Loss::Update(k)) => {
                        let (row, target, _) = self.assignment(h, k)?;
                        rows.push((row, finish(target.token)?));
                    }
                    _ => (),
                }
            }
            if let Some(family) = self.places.families.get(&slot) {
                // These dates belong to the one lexical binding. An
                // initializer may keep a field address until its final
                // inspection. An assignment after any take may fill a hole.
                let mut installed = None;
                for (i, e) in h.events.iter().enumerate() {
                    match e.action {
                        Action::Enter { slot: s } if s == slot => {
                            rows.push((e.row, b.scope.first));
                            installed = Some(i);
                        }
                        Action::Write { target, .. } | Action::WriteField { target, .. }
                            if target.slot == slot =>
                        {
                            if installed.is_none() {
                                rows.push((e.row, finish(target.token)?));
                            }
                            installed = match e.action {
                                Action::WriteField { .. }
                                    if h.parts.remaining[&i].len() != b.members.len() =>
                                {
                                    None
                                }
                                _ => Some(i),
                            };
                        }
                        Action::Read {
                            source,
                            mode: Mode::Move,
                            ..
                        } if source.slot == slot => installed = None,
                        Action::Borrow { source, .. }
                            if source.slot == slot
                                && (b.mutable || matches!(b.ty, Kind::Mutable(_))) =>
                        {
                            rows.push((source.token.first, e.row))
                        }
                        _ => {}
                    }
                }
                for end in &h.shared.ends {
                    if h.shared.loans[&end.issue].owner != slot {
                        continue;
                    }
                    if !b.mutable
                        && !matches!(b.ty, Kind::Mutable(_))
                        && !matches!(h.events[end.issue].action,
                        Action::Borrow{access,..} if access.kind==BorrowKind::Mutable)
                    {
                        continue;
                    }
                    let last = &h.events[end.after];
                    match last.action {
                        Action::Inspect { slot, .. } => {
                            rows.push((last.row, f.bindings[slot].declared.last))
                        }
                        Action::Write { target, .. } | Action::Store { target, .. } => {
                            rows.push((last.row, finish(target.token)?))
                        }
                        _ => {}
                    }
                }
                for &s in family {
                    self.columns[s].unsettled = rows.clone();
                }
                continue;
            }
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
                match h.events[change.order].action {
                    Action::Enter { .. } => rows.push((change.row, b.scope.first)),
                    Action::Write { target, .. } if target.slot == slot => {
                        if before == Access::None {
                            rows.push((change.row, finish(target.token)?));
                        }
                    }
                    // The end of a loan by an assignment or an initializer.
                    Action::Write { target, .. } | Action::Store { target, .. }
                        if target.slot != slot && (b.mutable || before != after) =>
                    {
                        rows.push((change.row, finish(target.token)?));
                    }
                    Action::Inspect { slot: by, .. }
                        if by != slot && (b.mutable || before != after) =>
                    {
                        rows.push((change.row, f.bindings[by].declared.last));
                    }
                    _ => (),
                }
                before = after;
            }
            for e in h.events {
                if let Action::Borrow { source, .. } = e.action {
                    if source.slot == slot && b.mutable {
                        rows.push((source.token.first, e.row));
                    }
                }
            }
            self.columns[slot].unsettled = rows;
        }
        Ok(())
    }

    fn calculated(h: &Facts<'_>, k: Id, by: Id, seen: &mut BTreeSet<Id>) -> Result<(Kind, Site)> {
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

    pub fn derive(file: &File, f: &Function, h: &Facts<'_>) -> Result<Self> {
        use Action::*;
        let mut literal = h.literal;
        let mut c = Self {
            places: crate::steps::groups::Groups::new(f, h.events, &h.gaps, &h.parts),
            ..Self::default()
        };
        c.declarations(file, f)?;
        c.field_headings(f, h)?;
        c.replacements(f, h)?;
        c.constructions(file, f, h)?;
        let mut discards = h.discards.iter();
        let mut seen = BTreeSet::new();
        let mut replacement: Option<(Slot, Id)> = None;
        let mut exit = vec![None; f.bindings.len()];
        for (i, e) in h.events.iter().enumerate() {
            let row = e.row;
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
                                    } => {
                                        let field = h.events[k].action.selection().map(|(_, s)| s);
                                        let (s, name, ty) = c.operand(source, field);
                                        if field.is_some()
                                            || h.shared
                                                .references
                                                .values()
                                                .any(|r| r.lost == Some(Loss::Read(k)))
                                        {
                                            let col = &mut c.columns[s];
                                            let word =
                                                Sentence::event(k, Claim::Read(name), source.token)
                                                    .to(field.map(|f| f.token));
                                            col.add(k, h.events[k].row, word, col.full);
                                        }
                                        ty
                                    }
                                    Read {
                                        source,
                                        mode: Mode::Update,
                                        ref field,
                                        ..
                                    } => {
                                        let dest =
                                            h.events.get(i + 1).context("update without store")?;
                                        ensure!(
                                            pos == 0
                                                && k + 1 == i
                                                && matches!(dest.action, Write{target,input:Input::Computed(id)}|WriteField{target,input:Input::Computed(id),..} if id==i && target==source)
                                                && dest.action.destination_field()
                                                    == field.as_ref(),
                                            "compound target changed"
                                        );
                                        c.operand(source, field.as_ref()).2
                                    }
                                    Load {
                                        source,
                                        implicit,
                                        ref result,
                                        ..
                                    } => {
                                        if implicit {
                                            ensure!(
                                                pos == 0
                                                    && k + 1 == i
                                                    && matches!(h.events.get(i+1).map(|e|&e.action),
                                             Some(Store{target,input:Input::Computed(by),field,..}) if *by==i && *target==source
                                             && field.as_ref()==h.events[k].action.selection().map(|(_,s)|s)),
                                                "wrong indirect update"
                                            )
                                        }
                                        c.load(h, k, ReadFor::Calculation, None)?;
                                        result.clone()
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
                            c.use_input(h, *k, Destination::Argument(i), &mut seen)?;
                        } else if let Input::Computed(k) = arg {
                            Self::calculated(h, *k, i, &mut seen)?;
                        }
                    }
                }
                Build { .. } => c.fields(h, i, &mut seen)?,
                Write { target, input }
                | WriteField { target, input, .. }
                | Store { target, input, .. } => {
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
                    if let Store {
                        receipt, ref field, ..
                    } = e.action
                    {
                        ensure!(
                            drops(&c.receives(h, i, slot)?) == dropped.is_some(),
                            "wrong projected destruction"
                        );
                        if let Some(old) = dropped {
                            ensure!(
                                matches!(h.events[old].action,DropThrough{target:p,receipt:r,field:ref f} if p==*target&&r==receipt && f==field),
                                "different replaced object"
                            )
                        }
                    } else if let Some(old) = dropped {
                        ensure!(
                            match h.events[old].action {
                                Drop {
                                    cause: Cause::Replace(x),
                                    ..
                                } => x == slot && matches!(e.action, Write { .. }),
                                Drop {
                                    cause: Cause::Field { slot: x, index },
                                    ..
                                } =>
                                    x == slot
                                        && e.action
                                            .destination_field()
                                            .is_some_and(|s| s.index == index),
                                _ => false,
                            },
                            "destruction at a different address"
                        )
                    }
                    if let Some(field) = e.action.destination_field() {
                        ensure!(
                            (f.bindings[slot].mutable || matches!(e.action, Store { .. }))
                                && !reference(&field.ty),
                            "invalid field assignment"
                        );
                        if let Input::From(k) = *input {
                            ensure!(
                                k < i && supply(f, h.events, k)? == &field.ty,
                                "wrong field supplier"
                            );
                        }
                    }
                    match *input {
                        Input::From(k)
                            if matches!(f.bindings[slot].ty, Kind::Mutable(_))
                                && matches!(e.action, Write { .. })
                                && (h.events[k].row != row
                                    || k + 1 != i
                                    || h.closes
                                        .iter()
                                        .any(|end| end.cut == i && !end.slots.is_empty())) =>
                        {
                            ensure!(seen.insert(k) && dropped.is_none(), "repeated pointer");
                            c.block_input(file, f, h, i, k)?;
                        }
                        Input::From(k) => {
                            c.use_input(h, k, Destination::Binding(i, *target, dropped), &mut seen)?
                        }
                        Input::Constant | Input::Computed(_) if h.indirect.contains_key(&i) => {
                            let (p, site) = &h.indirect[&i];
                            let ty = c.receives(h, i, slot)?;
                            let field = e.action.destination_field();
                            let col = &mut c.columns[c.places.column(target.subject(field))];
                            ensure!(scalar(&ty) && dropped.is_none(), "not a scalar assignment");
                            let origin = if let Input::Computed(k) = *input {
                                ensure!(
                                    Self::calculated(h, k, i, &mut seen)?.0 == ty,
                                    "wrong calculation target"
                                );
                                WriteFrom::Calculation
                            } else {
                                WriteFrom::Literal
                            };
                            let word = Sentence::event(
                                i,
                                Claim::IndirectWrite(p.clone(), ty, origin),
                                target.token,
                            )
                            .to(field.map(|s| s.token))
                            .to(*site);
                            col.add(i, row, word, col.full)
                        }
                        Input::Constant | Input::Computed(_) => {
                            let field = e.action.destination_field();
                            let (col, name, ty) = c.operand(*target, field);
                            if let Input::Computed(k) = *input {
                                ensure!(
                                    Self::calculated(h, k, i, &mut seen)?.0 == ty,
                                    "wrong calculation recipient"
                                );
                            }
                            let word = Sentence::event(i, Claim::Assigned(name, ty), target.token)
                                .to(field.map(|s| s.token));
                            ensure!(dropped.is_none(), "scalar replacement drop");
                            c.columns[col].install(i, row, word, None);
                        }
                    }
                }
                Unused { value } => {
                    let id = *value;
                    ensure!(id < i && seen.insert(id), "reused discard");
                    let kind = supply(f, h.events, id)?;
                    ensure!(
                        (whole(kind) || matches!(kind, Kind::Mutable(_))) && !drops(kind),
                        "unaccounted drop"
                    );
                    let at = discards.next().context("missing statement")?;
                    ensure!(row == at.last, "wrong end of unused value");
                    let e = &h.events[id];
                    match &e.action {
                        Read {
                            source,
                            mode,
                            field,
                            ..
                        } => {
                            let (s, name, _) = c.operand(*source, field.as_ref());
                            let col = &mut c.columns[s];
                            let (claim, after) = match mode {
                                Mode::Move if takes(kind) => {
                                    (Claim::UnusedMove(name), Access::None)
                                }
                                Mode::Copy if !takes(kind) => (Claim::UnusedCopy(name), col.full),
                                _ => bail!("wrong unused transfer"),
                            };
                            col.add(
                                id,
                                e.row,
                                Sentence::event(id, claim, source.token)
                                    .to(field.as_ref().map(|s| s.token)),
                                after,
                            );
                        }
                        Call { path, .. } => {
                            let word = Sentence::event(
                                id,
                                Claim::UnusedResult(c.calls[&id].0.clone(), kind.clone()),
                                *path,
                            );
                            c.free.insert(id, (e.row, None, word));
                        }
                        Load {
                            implicit: false, ..
                        } => c.load(h, id, ReadFor::Unused, None)?,
                        Build { .. } => c.unused(h, id)?,
                        _ => bail!("unrecognized unused value"),
                    }
                }
                DropThrough { target, .. } => ensure!(
                    replacement.replace((target.slot, i)).is_none(),
                    "two outstanding replacement drops"
                ),
                Drop { value, cause } => match *cause {
                    Cause::Field { slot, index } => ensure!(
                        f.bindings[slot]
                            .members
                            .get(index)
                            .is_some_and(history::Member::drops)
                            && replacement.replace((slot, i)).is_none(),
                        "unpaired field replacement"
                    ),
                    Cause::Replace(s) => ensure!(
                        drops(&f.bindings[s].ty) && replacement.replace((s, i)).is_none(),
                        "unpaired replacement"
                    ),
                    Cause::Exit(s) => {
                        ensure!(exit[s].replace((i, *value)).is_none(), "repeated exit")
                    }
                    Cause::Discard => {
                        let s = c.columns.len();
                        let n = s + 1 - c.places.named();
                        let kind = supply(f, h.events, *value)?;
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
                        c.columns[s].close(i, row, vec![word], Some(i));
                    }
                },
                Return {
                    input: Input::From(k),
                } => c.use_input(h, *k, Destination::Return, &mut seen)?,
                Return { input } => {
                    let token = match *input {
                        Input::Computed(k) => {
                            let (ty, site) = Self::calculated(h, k, i, &mut seen)?;
                            ensure!(ty == f.result, "calculated return");
                            site
                        }
                        Input::Constant => {
                            let at = literal.take().context("missing return operand")?;
                            let link = literals::result(file, at)?;
                            ensure!(link.first == row, "literal return date");
                            link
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
                Retire { slot } => {
                    ensure!(
                        matches!(f.bindings[*slot].ty, Kind::Mutable(_))
                            && f.bindings[*slot].scope.last == row,
                        "wrong storage boundary"
                    );
                }
                Inspect { .. } | Complete { .. } => {}
                Read { .. } | Borrow { .. } | Load { .. } => {} // charged to the consumer, if any
            }
        }
        ensure!(
            literal.is_none() && replacement.is_none() && discards.next().is_none(),
            "unused destructor"
        );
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
                    let field = e.action.selection().map(|(_, s)| s);
                    let (s, name, ty) = c.operand(*source, field);
                    ensure!(
                        scalar(&ty) || matches!(ty, Kind::Shared(_)),
                        "missing whole discard"
                    );
                    let col = &mut c.columns[s];
                    let word = Sentence::event(id, Claim::UnusedCopy(name), source.token)
                        .to(field.map(|s| s.token));
                    col.add(id, e.row, word, col.full);
                }
                Load {
                    implicit: false,
                    result,
                    ..
                } if scalar(result) => c.load(h, id, ReadFor::Unused, None)?,
                Load { .. } => bail!("indirect read without a consumer"),
                Borrow { .. } => bail!("borrow without a consumer"),
                Read { .. } => bail!("move without a consumer"),
                Build { .. } => bail!("construction without a consumer"),
                Call { result, .. } if !scalar(result) => bail!("result without a consumer"),
                _ => {}
            }
        }
        c.remainders(f, h)?;
        let mut survivors = c.loans(file, f, h)?;
        ensure!(discards.next().is_none(), "missing discard");
        for end in &h.closes {
            let brace = end_token(file, end.block, "}")?;
            for &s in &end.slots {
                let b = &f.bindings[s];
                ensure!(b.scope == end.block, "wrong closing brace");
                let (why, destruction) = match (h.exit[s], exit[s]) {
                    (State::Partial(receipt), d) => c.partial_exit(f, h, s, receipt, d)?,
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
                let words = std::iter::once(word).chain(survivors.remove(&s)).collect();
                c.columns[s].close(end.cut, b.scope.last, words, destruction);
            }
        }
        ensure!(survivors.is_empty(), "storage end without brace");
        for col in &mut c.columns {
            col.changes.sort_by_key(|change| change.order);
        }
        c.settle(file, f, h)?;
        c.statements(f, h)?;
        c.excerpt(file, f, h);
        Ok(c)
    }
}
