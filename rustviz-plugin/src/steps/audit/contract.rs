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
    full: Access,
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
        Action::Read { source, .. } => &f.bindings[source.slot].ty,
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
        .take_while(|x| matches!(x, Variable(_)))
        .count();
    args.iter().enumerate().map(move |(i, input)| {
        let site = match input {
            Variable(_) if i >= args.len() - trailing => end,
            Variable(p) => p.token,
            Produced(x) => x.site,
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
        if loan.is_some_and(|a| !a.through) {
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
                .to(Some(target.token))
                .to(Some(end))
        };
        let sender = &mut self.columns[p.slot];
        let start = both(
            k,
            Claim::OutOfBlock {
                source: var.label.clone(),
                name: dest.label.clone(),
                loan,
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
                source, ref mode, ..
            } => {
                let by_move = *mode == Mode::Move;
                ensure!(
                    *mode != Mode::Update && by_move == takes(&self.columns[source.slot].kind),
                    "wrong read mode"
                );
                (Slot(source.slot), source.token, by_move)
            }
            Action::Lend { value, site, .. } => {
                let Slot(s) = self.transfers.get(&value).context("unowned temporary")?.to else {
                    bail!("temporary without a column")
                };
                (Slot(s), site, false)
            }
            Action::Borrow { source, .. }
            | Action::Load {
                source,
                implicit: false,
                ..
            } => (Slot(source.slot), source.token, false),
            Action::Call {
                path, ref result, ..
            } => (Call(id), path, takes(result)),
            _ => bail!("invalid operand"),
        };
        let (dest, token) = match to {
            Destination::Argument(i) => (Call(i), Some(self.calls[&i].1)),
            Destination::Discard(s) => (Slot(s), None),
            Destination::Binding(_, p, _) => (Slot(p.slot), Some(p.token)),
            Destination::Return => (Caller, None),
        };
        let target = if dest == Caller {
            To::Caller
        } else {
            To::Named(self.name(dest).into())
        };
        let who = self.name(from).to_owned();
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
                (Action::Read { .. }, Slot(s)) => {
                    (self.columns[s].kind.clone(), WriteFrom::Binding(who))
                }
                _ => bail!("unsupported indirect input"),
            };
            ensure!(takes(&ty) == moves, "wrong transfer to pointee");
            Claim::IndirectWrite(p.clone(), ty, src)
        } else if let Some((p, _)) = source {
            Claim::IndirectCopy(p.clone(), ReadFor::Transfer(target))
        } else {
            match (from, moves) {
                (Slot(_), false) if matches!(e.action, Action::Lend { .. }) => {
                    let Call(call) = dest else {
                        bail!("temporary lent without consumer")
                    };
                    let Action::Lend { access, .. } = e.action else {
                        unreachable!()
                    };
                    ensure!(
                        matches!(h.events[call].action, Action::Call { .. }),
                        "wrong temporary consumer"
                    );
                    Claim::CallBorrow {
                        owner: who,
                        call: self.name(dest).into(),
                        access,
                        readers: None,
                        separate_end: false,
                        weakened: false,
                        joined: false,
                        still: None,
                    }
                }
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
                            access,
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
                        // Only promise a duration when this call really
                        // has the last demand. push can save an address.
                        let end = h
                            .shared
                            .ends
                            .iter()
                            .find(|e| e.issue == id)
                            .context("missing argument end")?;
                        let separate_end = match end.by {
                            Holder::Storage { .. } => true,
                            Holder::Argument { operand, call } if call == i => {
                                ensure!(
                                    operand == id
                                        && matches!(h.events[end.after].action,Action::Complete{call} if call==i),
                                    "wrong direct call end"
                                );
                                false
                            }
                            _ => {
                                ensure!(end.after >= i, "missing call use");
                                true
                            }
                        };
                        Claim::CallBorrow {
                            readers: None,
                            separate_end,
                            weakened: h.shared.forwarded.get(&id).is_some_and(|steps| {
                                steps.iter().any(|s| s.kind == BorrowKind::Shared)
                            }),
                            access,
                            joined: false,
                            still: None,
                            owner: who,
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
                        Call(i) => {
                            let Action::Call {
                                ref args,
                                ref views,
                                ..
                            } = h.events[i].action
                            else {
                                bail!("missing call")
                            };
                            let position = args
                                .iter()
                                .position(|a| *a == Input::From(id))
                                .context("unsupplied argument")?;
                            match views.get(&position) {
                                Some(history::View::Text | history::View::Slice) => {
                                    Claim::ShareContents {
                                        call: self.name(dest).into(),
                                        pointer: who,
                                    }
                                }
                                Some(history::View::MutableSlice) => {
                                    bail!("mutable view through shared reference")
                                }
                                None => Claim::Copy(who, target),
                            }
                        }
                        _ => bail!("missing shared destination"),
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
                            _ => Claim::Assigned(self.name(dest).into(), result.clone()),
                        }
                    }
                }
                _ => bail!("unexpected producer"),
            }
        };
        let payment = match to {
            Destination::Binding(write, _, _)
                if id + 1 < write
                    && matches!(
                        e.action,
                        Action::Call {
                            result: Kind::UNIT,
                            ..
                        }
                    ) =>
            {
                ensure!(
                    h.events[id + 1..write]
                        .iter()
                        .all(|e| matches!(e.action, Action::EndTemporary { .. })),
                    "unexpected delay in unit delivery"
                );
                write
            }
            _ => id,
        };
        let word = Sentence::event(payment, claim, origin)
            .to(token)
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
                    let col = &mut self.columns[p.slot];
                    col.changes.push(Change {
                        order: write,
                        row,
                        words: vec![word.clone()],
                        destruction: drop,
                        after: Some(col.full),
                    });
                } else {
                    self.columns[p.slot].install(
                        write,
                        row,
                        word.clone(),
                        drop.map(|d| (d, p.token)),
                    );
                }
            }
            Destination::Discard(s) => self.columns[s].add(id, row, word.clone(), Access::Read),
            _ => {}
        }
        self.transfers.insert(
            payment,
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
    fn assignment(&self, h: &Facts<'_>, k: Id) -> Result<(usize, written::Place)> {
        let cause = h.events.get(k).context("missing cause of loss")?;
        let (slot, dropped) = match cause.action {
            Action::Drop {
                cause: Cause::Replace(slot),
                ..
            } => (slot, true),
            Action::DropThrough { target, .. } => (target.slot, true),
            Action::Write { target, .. } | Action::Store { target, .. } => (target.slot, false),
            _ => bail!("loss outside an assignment"),
        };
        let dot = self
            .columns
            .get(slot)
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
        let (Action::Write { target, .. } | Action::Store { target, .. }) = store.action else {
            bail!("missing write")
        };
        ensure!(
            target.slot == slot && cause.row == store.row && store.row == dot.row,
            "split replacement"
        );
        Ok((dot.row, target))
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
            for (_, loss) in h.obstacles(slot) {
                match loss {
                    Loss::SharedBorrow(k) => {
                        let Action::Borrow { source, .. } = h.events[k].action else {
                            bail!("missing shared address")
                        };
                        let dot = self.columns[source.slot]
                            .changes
                            .iter()
                            .find(|c| c.order == k)
                            .context("missing shared borrow dot")?;
                        rows.push((source.token.first, dot.row));
                    }
                    Loss::Replace(k) | Loss::Update(k) => {
                        let (row, target) = self.assignment(h, k)?;
                        rows.push((row, finish(target.token)?));
                    }
                    _ => (),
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

    fn temporary(
        &mut self,
        f: &Function,
        h: &Facts<'_>,
        value: Id,
        seen: &mut BTreeSet<Id>,
    ) -> Result<Slot> {
        let s = self.columns.len();
        let n = s + 1 - f.bindings.len();
        let kind = supply(f, h.events, value)?;
        ensure!(whole(kind), "temporary type");
        self.columns.push(Column {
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
        self.use_input(h, value, Destination::Discard(s), seen)?;
        Ok(s)
    }

    pub fn derive(file: &File, f: &Function, h: &Facts<'_>) -> Result<Self> {
        use Action::*;
        let mut literal = h.literal;
        let mut c = Self::default();
        c.declarations(file, f)?;
        c.constructions(file, f, h)?;
        let mut discards = h.discards.iter();
        let mut seen = BTreeSet::new();
        let mut replacement: Option<(Slot, Id)> = None;
        let mut exit = vec![None; f.bindings.len()];
        for (i, e) in h.events.iter().enumerate() {
            let row = e.row;
            if matches!(e.action, Lend { .. } | EndTemporary { .. }) {
                c.groups.insert(Fact::Event(i), Fact::Event(i));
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
                                    } => {
                                        if h.shared
                                            .references
                                            .values()
                                            .any(|r| r.lost == Some(Loss::Read(k)))
                                            || h.shared.blocked.values().any(|b| {
                                                b.bridge.is_none() && b.cause == Loss::Read(k)
                                            })
                                        {
                                            let col = &mut c.columns[source.slot];
                                            let word = Sentence::event(
                                                k,
                                                Claim::Read(col.label.clone()),
                                                source.token,
                                            );
                                            col.add(k, h.events[k].row, word, col.full);
                                        }
                                        f.bindings[source.slot].ty.clone()
                                    }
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
                                             Some(Store{target,input:Input::Computed(by),..}) if *by==i && *target==source),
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
                            if let Lend { site, access, .. } = h.events[*k].action {
                                if access.kind == BorrowKind::Reserved {
                                    let end = i - 1;
                                    ensure!(
                                        matches!(h.events[end].action,Complete{call} if call==i),
                                        "missing activation"
                                    );
                                    let Subject::Slot(slot) = c.transfers[k].from else {
                                        bail!("missing receiver")
                                    };
                                    let col = &mut c.columns[slot];
                                    let name = c.calls[&i].0.clone();
                                    let claim = Claim::Returned {
                                        access,
                                        owner: col.label.clone(),
                                        call: name.clone(),
                                        still: None,
                                    };
                                    let word = Sentence::event(end, claim, *path).to(Some(site));
                                    let row = h.events[end].row;
                                    col.add(end, row, word.clone(), col.full);
                                    c.groups.insert(Fact::Event(end), Fact::Event(end));
                                    let sign = vec![Sentence::at(
                                        Fact::Function(i),
                                        Claim::Function(name),
                                        *path,
                                    )];
                                    ensure!(
                                        c.transfers
                                            .insert(
                                                end,
                                                Transfer {
                                                    row,
                                                    from: Subject::Call(i),
                                                    to: Subject::Slot(slot),
                                                    moves: false,
                                                    word,
                                                    sign
                                                }
                                            )
                                            .is_none(),
                                        "reused activation"
                                    );
                                }
                            }
                        } else if let Input::Computed(k) = arg {
                            Self::calculated(h, *k, i, &mut seen)?;
                        }
                    }
                }
                Build { .. } => c.fields(h, i, &mut seen)?,
                Write { target, input } | Store { target, input, .. } => {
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
                    if let Store { receipt, .. } = e.action {
                        ensure!(
                            drops(&c.receives(h, i, slot)?) == dropped.is_some(),
                            "wrong projected destruction"
                        );
                        if let Some(old) = dropped {
                            ensure!(
                                matches!(h.events[old].action,DropThrough{target:p,receipt:r} if p==*target&&r==receipt),
                                "different replaced object"
                            )
                        }
                    } else if let Some(old) = dropped {
                        ensure!(
                            matches!(h.events[old].action, Drop { .. }),
                            "direct and indirect replacement mixed"
                        )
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
                            let col = &mut c.columns[slot];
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
                            .to(*site);
                            col.add(i, row, word, col.full)
                        }
                        Input::Constant | Input::Computed(_) => {
                            let b = &f.bindings[slot];
                            if let Input::Computed(k) = *input {
                                ensure!(
                                    Self::calculated(h, k, i, &mut seen)?.0 == b.ty,
                                    "wrong calculation recipient"
                                );
                            }
                            let word = Sentence::event(
                                i,
                                Claim::Assigned(b.label.clone(), b.ty.clone()),
                                target.token,
                            );
                            ensure!(dropped.is_none(), "scalar replacement drop");
                            c.columns[slot].install(i, row, word, None);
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
                Lend { value, .. } => {
                    c.temporary(f, h, *value, &mut seen)?;
                }
                EndTemporary {
                    value,
                    end,
                    dropped,
                } => {
                    let Subject::Slot(s) = c.transfers.get(value).context("missing owner")?.to
                    else {
                        bail!("wrong temporary closing")
                    };
                    let n = s + 1 - f.bindings.len();
                    let kind = supply(f, h.events, *value)?;
                    let len = file
                        .text
                        .get(..*end)
                        .and_then(|s| s.chars().last())
                        .context("missing closing character")?
                        .len_utf8();
                    let token = file
                        .range(*end - len, *end)
                        .context("temporary scope end")?;
                    ensure!(
                        drops(kind) == *dropped && row == token.last,
                        "wrong temporary destruction"
                    );
                    let word = Sentence::event(i, Claim::TemporaryEnd(kind.clone(), n), token);
                    c.columns[s].close(i, row, vec![word], dropped.then_some(i));
                }
                Drop { value, cause } => match *cause {
                    Cause::Replace(s) => ensure!(
                        drops(&f.bindings[s].ty) && replacement.replace((s, i)).is_none(),
                        "unpaired replacement"
                    ),
                    Cause::Exit(s) => {
                        ensure!(exit[s].replace((i, *value)).is_none(), "repeated exit")
                    }
                    Cause::Discard => {
                        let s = c.temporary(f, h, *value, &mut seen)?;
                        let n = s + 1 - f.bindings.len();
                        let kind = supply(f, h.events, *value)?;
                        ensure!(drops(kind), "drop without glue");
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
                    let b = &f.bindings[source.slot];
                    ensure!(
                        scalar(&b.ty) || matches!(b.ty, Kind::Shared(_)),
                        "missing whole discard"
                    );
                    let copy = Claim::UnusedCopy(b.label.clone());
                    let col = &mut c.columns[source.slot];
                    col.add(id, e.row, Sentence::event(id, copy, source.token), col.full);
                }
                Load {
                    implicit: false,
                    result,
                    ..
                } if scalar(result) => c.load(h, id, ReadFor::Unused, None)?,
                Load { .. } => bail!("indirect read without a consumer"),
                Borrow { .. } | Lend { .. } => bail!("borrow without a consumer"),
                Read { .. } => bail!("move without a consumer"),
                Build { .. } => bail!("construction without a consumer"),
                Call { result, .. } if !scalar(result) => bail!("result without a consumer"),
                _ => {}
            }
        }
        let mut survivors = c.loans(file, f, h)?;
        ensure!(discards.next().is_none(), "missing discard");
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
