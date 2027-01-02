//! Obligations, computed from consumers. A write, argument, return
//! or discard names the exact value it consumes. Look up its producer
//! there. In particular a delayed argument never reads the slot again.
//! This pass uses no x or y coordinates and no proposed sign or dot.
mod activations;
mod arms;
mod basis;
pub(super) use basis::{Facts, Program};
mod conclusion;
pub(super) use conclusion::{check_conclusion, conclusion, JointEvidence};
mod construction;
mod excerpt;
mod indirect;
mod literals;
mod loans;
pub(super) use loans::{corresponding, extension};
mod statements;
pub(super) use excerpt::excerpt;
mod references;
mod results;
mod subjects;
pub(super) use arms::arm_label;
pub(super) use results::{results, ResultPlace};
pub(super) use subjects::{subjects, Tested};

use super::super::{
    history::{
        Action, Cause, Holder, Input, Label, Loss, Mode, Origin, Selector, SliceRange, State,
    },
    words::{
        BorrowKind, Change as Why, EndCause, Exit, Ground, Hidden, Pointee, ReadFor, Referent,
        Restriction, To, Transfer as Behaviour, WriteFrom,
    },
    written,
};
use super::captions::{Fact, Sentence};
use super::*;
use crate::steps::file::Listing as File;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

impl Change {
    /// The dereference is a property of this change, on this
    /// column. A release at the same operation does not carry it.
    pub fn through(&self, h: &Facts<'_>, slot: Slot) -> bool {
        if !matches!(self.words[0].fact, Fact::Event(_)) {
            return false;
        }
        match &h.events[self.order].action {
            Action::Load { source, .. } => source.slot == slot,
            Action::Store { target, .. } => target.slot == slot,
            _ => false,
        }
    }

    // Order alone is not identity. Entry releases are *before*
    // the event of the same number. Ordinary releases are after
    // it. Neither one can pay for the operation at that number.
    fn marks(&self, event: Id) -> bool {
        self.order == event && !matches!(self.words[0].fact, Fact::Release(_) | Fact::End(_))
    }
}

pub(super) struct Interval {
    pub inline: Option<usize>,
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
    pub shadows: Vec<(Site, Option<Site>)>,
    // The row of a change's dot and that of the change, if they
    // differ. The join has a fact but offers no edit.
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
    // An unkept address can be explained on the sign for this transfer.
    pub sign: Option<Sentence>,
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
    pub word: Sentence,
}

#[derive(Default)]
pub(super) struct Contract {
    pub after: BTreeMap<Slot, loans::After>,
    pub columns: Vec<Column>,
    pub omitted: BTreeSet<Slot>,
    pub requests: Vec<(usize, bool)>,
    pub transfers: BTreeMap<Id, Transfer>,
    // Position of each release among the releases on this page.
    pub release_rank: Vec<usize>,
    // Equivalent payments on different visits share a class and ordinal.
    pub release_class: Vec<(usize, usize, usize)>,
    pub free: BTreeMap<Id, FreeSign>,
    // These call signs describe the particular test or argument
    // supplied here, in addition to identifying the callee.
    pub explained: BTreeSet<Id>,
    pub calls: BTreeMap<Id, (String, Site)>,
    subscripts: BTreeSet<Id>,
    pub builds: BTreeMap<Id, Diamond>,
    pub loose: BTreeMap<Fact, (Subject, usize, Sentence)>,
    pub loans_inside: BTreeMap<Id, Sentence>,
    pub conflicts: BTreeMap<Slot, Sentence>,
    pub groups: BTreeMap<Fact, Fact>,
    // Per-visit inverses of branching glyph keys. Each must identify
    // exactly one local event, even if captions happen to be equal.
    pub printed: BTreeMap<Fact, Id>,
    pub(super) fresh: BTreeMap<Id, (Id, written::Place)>,
    reader_sites: BTreeMap<Id, Vec<Site>>,
    extended: BTreeMap<Id, Sentence>,
    results: BTreeMap<Id, Sentence>,
    unused: BTreeSet<Id>,
    // Exact exceptions derived from the field text and its operand.
    pub direct_literals: BTreeSet<(Id, usize)>,
    // An arm can supply an address or a result column before the
    // instruction that records it. Keep both the receipt and the
    // position of the transfer that fills it.
    pub deliveries: BTreeMap<Id, (Id, usize)>,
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

// A return and the sign of a saved literal have no named
// binding at a join. Both mark their supplying expression,
// including when the actual transfer follows an adjustment.
fn marks_supplier(action: &Action) -> bool {
    matches!(
        action,
        Action::Return { .. }
            | Action::Save {
                input: Input::Constant,
                ..
            }
    )
}

pub(super) fn supply<'a>(
    f: &'a Function,
    events: &'a [history::Event],
    id: Id,
) -> Result<&'a Kind> {
    Ok(match &events.get(id).context("unknown producer")?.action {
        Action::Read { source, .. } => &f.bindings[source.slot].ty,
        Action::Compute {
            operator: history::Operator::CopyElement,
            result: result @ Kind::Shared(_),
            ..
        }
        | Action::Call { result, .. }
        | Action::Build { result, .. }
        | Action::Save { result, .. }
        | Action::Load { result, .. } => result,
        _ => bail!("missing value producer"),
    })
}

fn temporary_type(events: &[history::Event], id: Id) -> Result<&Kind> {
    match &events.get(id).context("unknown temporary")?.action {
        Action::Compute { result, .. } | Action::Call { result, .. } if scalar(result) => {
            Ok(result)
        }
        Action::Call { result, .. } | Action::Build { result, .. } if whole(result) => Ok(result),
        _ => bail!("missing temporary producer"),
    }
}

fn spelling(raw: &str, f: &Function) -> String {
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
    // Compare the unqualified name with the compiled bindings.
    // Macro punctuation and qualified paths are already distinct.
    let single = {
        let mut lex = tokenize(&name, FrontmatterAllowed::No);
        matches!(lex.next().map(|t| t.kind), Some(K::Ident | K::RawIdent)) && lex.next().is_none()
    };
    if single {
        let id = rustc_parse::lexer::nfc_normalize(name.trim_start_matches("r#"));
        if f.bindings.iter().any(|b| id.as_str() == b.name) {
            name.push_str("()");
        }
    }
    name
}

// Spell a call from its instruction and the binding of its receiver.
// Only an indexing operation may have a label ending in ']'.
// The separate HIR check ties the first input to the expression
// before the brackets and the remaining inputs to its key.
fn callee(file: &File, f: &Function, h: &Facts<'_>, id: Id) -> Result<String> {
    let Some(Action::Call {
        path,
        args,
        requires,
        ..
    }) = h.events.get(id).map(|e| &e.action)
    else {
        bail!("missing call behind name")
    };
    let text = fragment(file, *path).context("missing call spelling")?;
    let key = spelling(text, f);
    if !text.starts_with('[') {
        ensure!(!key.ends_with(']'), "call name resembles an index");
        return Ok(key);
    }
    ensure!(
        text.ends_with(']') && matches!(requires.as_slice(), [r] if r.position == 0),
        "missing bracket or indexed input"
    );
    let Some(Input::From(i)) = args.first() else {
        bail!("missing receiver of index")
    };
    let source = match h.events.get(*i).map(|e| &e.action) {
        Some(
            Action::Read {
                source,
                mode: Mode::Share,
                ..
            }
            | Action::Borrow { source, .. },
        ) => source,
        _ => bail!("index on an unnamed value"),
    };
    let object = f.bindings.get(source.slot).context("indexed binding")?;
    let short = key.chars().count() <= 40
        && !key.chars().any(|c| {
            !matches!(c, '_' | '#' | '.' | '[' | ']' | '(' | ')' | '+' | '-' | '*')
                && !c.is_alphanumeric()
        });
    let suffix = if short { &key } else { "[…]" };
    Ok(format!("{}{suffix}", object.label))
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
        Kind::Value(String | Str | Slice(_) | Whole(_)) | Kind::Shared(_) | Kind::Mutable(_) => {
            false
        }
    }
}

// Exactly one target is possible. Even two copies of one variable
// in one call have different source event numbers.
enum Destination<'a> {
    Argument(Id),
    Saving(&'a ResultPlace),
    Discard(Slot),
    Binding(Id, written::Place, Option<Id>),
    Return,
}

// Compare a change at the start of an arm even with a close at
// the same event cut. The byte within the cut gives their order.
pub(super) fn completion(h: &Facts<'_>, end: &history::LoanEnd) -> (Id, usize) {
    match end.point {
        history::End::Use(u) => (u.after, usize::MAX),
        history::End::Entry { turn, .. } => {
            let t = &h.turns[turn];
            (t.start, t.fork.test.end)
        }
    }
}

pub(super) fn position(h: &Facts<'_>, rank: &[usize], d: &Change) -> ((Id, usize), Option<usize>) {
    match d.words[0].fact {
        Fact::Release(id) => (completion(h, &h.shared.ends[id]), Some(rank[id])),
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
            Subject::Build(i, n) if !self.printed.is_empty() => {
                Subject::Build(self.builds[&i].identity.sites[0].start, n).key(owner)
            }
            _ => p.key(owner),
        }
    }

    pub fn project(&mut self, h: &Facts<'_>) -> Result<()> {
        for (&id, (_, s)) in &self.calls {
            ensure!(
                self.printed.insert(Fact::Function(s.start), id).is_none(),
                "ambiguous call"
            );
        }
        for (&id, diamond) in &mut self.builds {
            diamond.identity = diamond.identity.printed(h);
            ensure!(
                self.printed.insert(diamond.identity.fact, id).is_none(),
                "ambiguous product"
            );
        }
        // Keep the visit-local keys of loose signs. Geometry pays
        // the input at the original event, or between two events.
        for (&key, (_, _, word)) in &mut self.loose {
            let (Fact::Event(id) | Fact::Element(id, _)) = key else {
                bail!("wrong product key")
            };
            *word = word.printed(h);
            ensure!(
                self.printed.insert(word.fact, id).is_none(),
                "ambiguous contribution"
            );
        }
        for word in self
            .transfers
            .values_mut()
            .flat_map(|t| std::iter::once(&mut t.word).chain(&mut t.sign))
            .chain(self.free.values_mut().map(|s| &mut s.word))
        {
            let before = word.fact;
            *word = word.printed(h);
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
        let at = p.token.first;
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
                through_return: h.shared.returned.contains(&k),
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

    // Only a column input can also date the end of a borrow.
    fn column_input(&self, id: Id, call: Id, row: usize) -> Option<&Transfer> {
        self.transfers.get(&id).filter(|input| {
            matches!(input.from, Subject::Slot(_))
                && input.to == Subject::Call(call)
                && input.row == row
        })
    }

    // A store through a pointer keeps the pointer. Its one sentence
    // already mentions the old value. A direct write replaces the slot.
    fn accept(
        &mut self,
        h: &Facts<'_>,
        write: Id,
        p: written::Place,
        drop: Option<Id>,
        word: Sentence,
    ) {
        let row = match self.deliveries.get(&write) {
            Some(&(supplier, usize::MAX)) => h.events[supplier].row,
            _ => h.events[write].row,
        };
        let col = &mut self.columns[p.slot];
        if h.indirect.contains_key(&write) {
            col.changes.push(Change {
                order: write,
                row,
                words: vec![word],
                destruction: drop,
                after: Some(col.full),
            });
        } else {
            col.install(write, row, word, drop.map(|d| (d, p.token)));
        }
    }

    fn use_input(
        &mut self,
        h: &Facts<'_>,
        id: Id,
        to: Destination<'_>,
        seen: &mut BTreeSet<Id>,
    ) -> Result<()> {
        use Subject::*;
        ensure!(seen.insert(id), "reused operand {id}");
        let visible = h.visible_source(id)?;
        if let Destination::Binding(write, ..) = to {
            if visible != id {
                // The private read and the installation share the
                // brackets' visible stop. A release at the read must
                // still follow both at that stop, including in an arm.
                if let Some(stamp) = self.deliveries.insert(write, (visible, usize::MAX)) {
                    ensure!(
                        stamp == (id, usize::MAX),
                        "different selected reference read"
                    );
                }
            }
        }
        let id = visible;
        if matches!(h.events[id].action, Action::Build { .. }) {
            return self.deliver(h, id, to);
        }
        let e = &h.events[id];
        let row = match to {
            Destination::Binding(w, ..)
                if matches!(e.action, Action::Call { .. }) && !self.deliveries.contains_key(&w) =>
            {
                h.events[w].row
            }
            _ => e.row,
        };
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
            } => (Call(id), path, takes(result) && !h.shared.weakens(id)),
            _ => bail!("invalid operand"),
        };
        let (dest, token) = match to {
            Destination::Argument(i) => (Call(i), Some(self.calls[&i].1)),
            Destination::Discard(s) => (Slot(s), None),
            Destination::Saving(r) => (Slot(r.slot), Some(r.anchor)),
            Destination::Binding(_, p, _) => (Slot(p.slot), Some(p.token)),
            Destination::Return => (Caller, None),
        };
        let target = if let Destination::Saving(r) = to {
            To::Named(format!("the result of the {} expression", r.keyword))
        } else if dest == Caller {
            To::Caller
        } else {
            To::Named(self.name(dest).into())
        };
        let who = self.name(from).to_owned();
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
        let word = if let Action::Read {
            mode: Mode::Field(field),
            ..
        } = &e.action
        {
            ensure!(
                dest == Caller && matches!(from, Slot(_)) && !moves,
                "field destination"
            );
            Sentence::event(
                id,
                Claim::FieldBorrow {
                    place: format!("{who}.{}", field.name),
                    as_slice: h.shared.slices.contains(&id),
                },
                origin,
            )
            .to(Some(field.token))
        } else if let Some(word) = self.results.get(&id).or_else(|| self.extended.get(&id)) {
            word.clone()
        } else {
            let indirect = match to {
                Destination::Binding(write, ..) => h.indirect.get(&write),
                _ => None,
            };
            let source = h.indirect.get(&id);
            let claim = if let Some((p, _)) = indirect {
                let (ty, src) = match (&e.action, from) {
                    (Action::Load { result, .. }, Slot(_)) => {
                        let (q, _) = source.context("missing indirect source")?;
                        (result.clone(), WriteFrom::Through(q.clone()))
                    }
                    (Action::Call { result, .. }, Call(_)) => {
                        (result.clone(), WriteFrom::Call(who))
                    }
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
                            id + 1 < call
                                && h.events[id + 1..call]
                                    .iter()
                                    .rev()
                                    .find(|e| !matches!(e.action, Action::EndTemporary { .. }))
                                    .is_some_and(
                                        |e| matches!(e.action,Action::Complete{call:k} if k==call)
                                    )
                                && matches!(h.events[call].action, Action::Call { .. }),
                            "wrong temporary consumer"
                        );
                        Claim::CallBorrow {
                            argument: None,
                            access,
                            owner: who,
                            call: self.name(dest).into(),
                            readers: None,
                            separate_end: false,
                            result: None,
                            as_slice: h.shared.slices.contains(&id),
                            weakened: h.weakened.contains(&id),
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
                            let weakened = access.kind == BorrowKind::Mutable
                                && matches!(kind, Kind::Shared(_));
                            ensure!(
                                weakened
                                    == h.shared.forwarded.get(&id).is_some_and(|v| v
                                        .last()
                                        .is_some_and(|a| a.kind == BorrowKind::Shared)),
                                "wrong reference permission"
                            );
                            Claim::Borrow {
                                through_return: h.shared.returned.contains(&id),
                                slice: h.shared.slices.contains(&id),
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
                                    .is_some_and(|a| a.issues.first() == Some(&id) && a.call == i),
                                "misdirected direct borrow"
                            );
                            let Action::Borrow { access, .. } = e.action else {
                                bail!("missing loan")
                            };
                            Claim::CallBorrow {
                                argument: Self::borrow_input(h, i, id)?,
                                as_slice: h.shared.slices.contains(&id),
                                result: None,
                                readers: None,
                                separate_end: !h.shared.ends.iter().any(|end| end.issue==id &&
                                    end.last().is_some_and(|u| {
                                        let at=match u.by {
                                            Holder::Replaced {last:history::Requirement::Use(at),..}=>at,
                                            _=>u.after
                                        };
                                        matches!(h.events[at].action, Action::Complete{call} if call==i)
                                    })),
                                weakened:h.weakened.contains(&id),
                                access,
                                joined: false,
                                still: None,
                                owner: who,
                                call: self.name(dest).into(),
                            }
                        }
                        Caller => {
                            ensure!(h.shared.returned.contains(&id), "wrong loan to the caller");
                            let Action::Borrow { access, .. } = e.action else {
                                bail!("missing returned borrow")
                            };
                            Claim::ReturnBorrow(who, access)
                        }
                        _ => bail!("borrow without receiver"),
                    },
                    (Slot(_), false) if h.shared.slices.contains(&id) => {
                        Claim::SliceRead(who, target)
                    }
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
                            Call(i) if self.subscripts.contains(&i) => {
                                if matches!(
                                    &self.results[&i].claim,
                                    Claim::ReferenceResult {
                                        to: crate::steps::words::Receipt::Element(_),
                                        ..
                                    }
                                ) {
                                    Claim::IndexRead(who)
                                } else {
                                    Claim::IndexThrough {
                                        name: who,
                                        index: self.calls[&i].0.clone(),
                                    }
                                }
                            }
                            Call(_) | Caller => Claim::Copy(who, target),
                            _ => bail!("missing shared destination"),
                        }
                    }
                    (Slot(_), false) if matches!(dest, Call(k) if self.subscripts.contains(&k)) => {
                        let Call(k) = dest else { unreachable!() };
                        let Action::Call { args, range, .. } = &h.events[k].action else {
                            bail!("missing subscript")
                        };
                        if let Some(bounds) = range {
                            let position = args
                                .iter()
                                .position(|a| *a == Input::From(id))
                                .context("missing bound")?;
                            let end = match (bounds, position) {
                                (SliceRange::From | SliceRange::Between, 1) => false,
                                (SliceRange::To, 1) | (SliceRange::Between, 2) => true,
                                _ => bail!("input in the wrong range position"),
                            };
                            Claim::Bound {
                                name: who,
                                end,
                                index: self.calls[&k].0.clone(),
                            }
                        } else if matches!(
                            &self.results[&k].claim,
                            Claim::ReferenceResult {
                                to: crate::steps::words::Receipt::Element(_),
                                ..
                            }
                        ) {
                            Claim::IndexKey(who)
                        } else {
                            Claim::Copy(who, target)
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
                                Slot(_) if matches!(to, Destination::Saving(..)) => {
                                    results::provides(h, origin, result, None)?
                                }
                                _ => Claim::Assigned(self.name(dest).into(), result.clone()),
                            }
                        }
                    }
                    _ => bail!("unexpected producer"),
                }
            };
            Sentence::event(payment, claim, origin)
                .to(token)
                .with_sites(source.map_or(&[], |p| p.1.as_slice()))
                .with_sites(indirect.map_or(&[], |p| p.1.as_slice()))
        };
        if let (Slot(_), &Destination::Binding(write, p, drop)) = (from, &to) {
            if let Some(receipt) = self.saved(h, id, write, p)? {
                self.accept(h, write, p, drop, receipt);
                return Ok(());
            }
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
                if let Some(&when) = self.deliveries.get(&write) {
                    ensure!(
                        when == (id, usize::MAX)
                            && drop.is_none()
                            && reference(&self.columns[p.slot].kind),
                        "different selected address"
                    );
                } else {
                    ensure!(row == h.events[write].row, "transfer dates differ");
                }
                self.accept(h, write, p, drop, word.clone());
            }
            Destination::Discard(s) => self.columns[s].add(id, row, word.clone(), Access::Read),
            _ => {}
        }
        self.transfers.insert(
            payment,
            Transfer {
                sign: None,
                row,
                from,
                to: dest,
                moves,
                word,
            },
        );
        Ok(())
    }

    fn declarations(&mut self, file: &File, f: &Function, h: &Facts<'_>) -> Result<()> {
        // A lexical interval can affect this visit only if the
        // declaration actually took place. A first receipt and a
        // declaration without an initializer both introduce a name.
        let mut present = vec![false; f.bindings.len()];
        for event in h.events {
            match event.action {
                Action::Enter { slot } | Action::Empty { slot } => present[slot] = true,
                Action::Write { target, .. } => present[target.slot] = true,
                _ => {}
            }
        }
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
                .zip(&present)
                .filter(|(v, here)| {
                    **here
                        && v.name == b.name
                        && b.declared.end <= v.declared.start
                        && v.declared.end < b.scope.end
                })
                .map(|(v, _)| (v.declared, (v.scope.end < b.scope.end).then_some(v.scope)))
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

    // Return the date of the act and the token identifying its place.
    // A replacing drop must be on this very dot.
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
                    c.marks(k)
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

    // A test inserted by extending an operand before its terminator
    // can see the state just before a write, inspection or release.
    // An equal state on both sides is true in between.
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
                            .find(|c| c.marks(k))
                            .context("missing immutable borrow dot")?;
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

    pub fn derive(
        self,
        file: &File,
        member: &Member<'_>,
        h: &Facts<'_>,
        grid: &Grid,
        places: &[ResultPlace],
        tests: &[Tested],
    ) -> Result<Self> {
        use Action::*;
        let mut literal = h.literal;
        let mut c = self;
        let f = member.f;
        c.declarations(file, f, h)?;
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
        c.references(file, grid, f, h)?;
        // Basis has verified the ordered union. A visit with no
        // operation at a particular semicolon has the same column
        // as all other visits, with no changes.
        let mut owners = vec![];
        for visit in &member.visits {
            for e in visit.events {
                if let Lend { value, site, .. } = e.action {
                    let kind = temporary_type(visit.events, value)?;
                    if whole(kind) {
                        owners.push((site, kind));
                    }
                }
            }
            for (s, kind) in &visit.discards {
                if drops(kind) {
                    owners.push((*s, kind));
                }
            }
        }
        owners.sort_by_key(|(s, _)| s.end);
        owners.dedup();
        let mut temporary = BTreeMap::new();
        for (at, kind) in owners {
            let n = temporary.len() + 1;
            ensure!(
                temporary
                    .insert(at.bounds(), (n, c.columns.len()))
                    .is_none(),
                "ambiguous temporary"
            );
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
        }
        let mut discards = h.discards.iter().peekable();
        let mut seen = BTreeSet::new();
        let mut borrowed = None;
        let mut replacement: Option<(Slot, Id)> = None;
        for (i, e) in h.events.iter().enumerate() {
            let mut row = e.row;
            if let Lend { value, .. } | EndTemporary { value, .. } = e.action {
                if scalar(temporary_type(h.events, value)?) {
                    if matches!(e.action, Lend { .. }) {
                        ensure!(value < i && seen.insert(value), "reused private input");
                    }
                    continue;
                }
                c.groups.insert(Fact::Event(i), Fact::Event(i));
            }
            if let Some(leaf) = e.arm_value {
                // Through a choice the supplier can precede both
                // a closing group and destruction of arm locals.
                let input = match &e.action {
                    Write { input, .. } | Save { input, .. } | Return { input } => input,
                    _ => bail!("unexpected arm value"),
                };
                let date = match input {
                    Input::Constant => literals::result(file, leaf, &h.constants)?.first,
                    Input::From(k) | Input::Computed(k) => {
                        ensure!(*k < i, "later arm supplier");
                        h.events[*k].row
                    }
                };
                if matches!(e.action, Write{target,..} if reference(&f.bindings[target.slot].ty))
                    || matches!(e.action, Save { ref result, .. } if reference(result))
                    || matches!(e.action, Return { .. } if reference(&f.result))
                {
                    let stamp = match *input {
                        Input::Constant => {
                            (h.positions.partition_point(|&p| p < leaf.end), leaf.end)
                        }
                        Input::From(k) => (k, usize::MAX),
                        Input::Computed(_) => bail!("computed reference"),
                    };
                    ensure!(
                        stamp.0 <= i && h.positions[i] >= leaf.end,
                        "address delivered before its supplier"
                    );
                    if h.positions[i] == leaf.end || marks_supplier(&e.action) {
                        ensure!(date == row, "wrong arm value date");
                    } else {
                        let end = h.positions[i];
                        ensure!(
                            file.range(end - 1, end)
                                .context("end of reference adjustment")?
                                .last
                                == row,
                            "wrong end of selected adjustment"
                        );
                    }
                    c.deliveries.insert(i, stamp);
                    row = date;
                } else {
                    ensure!(date == row, "wrong arm value date");
                }
            }
            // Grouping changes the extent of an expression. It
            // cannot move a delivery away from its producer.
            if let Return {
                input: Input::From(k) | Input::Computed(k),
            } = e.action
            {
                ensure!(k < i && h.events[k].row == row, "wrong return date");
            }
            if let Load {
                index: Some(index),
                implicit: false,
                ..
            } = &e.action
            {
                c.index(h, f, i, &index.key, &mut seen)?;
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
                            sign: None,
                            row,
                            from: Subject::Caller,
                            to: Subject::Slot(*slot),
                            moves: takes(&b.ty),
                            word,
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
                Compute {
                    operator: history::Operator::CopyElement,
                    kind,
                    result,
                    ..
                } => {
                    let (k, _) =
                        elements::copy(f, h.events, i)?.context("missing copied element")?;
                    ensure!(
                        seen.insert(k)
                            && (scalar(result)
                                || h.readings.contains_key(&i)
                                    && matches!(result, Kind::Shared(_)))
                            && *result != Kind::UNIT
                            && supply(f, h.events, k)? == kind,
                        "wrong element operand"
                    );
                }
                Compute { args, kind, .. } => {
                    for (pos, arg) in args.iter().enumerate() {
                        let supplied = match *arg {
                            Input::Constant => continue,
                            Input::Computed(k) => Self::calculated(h, k, i, &mut seen)?.0,
                            Input::From(k) => {
                                ensure!(k < i, "late arithmetic input");
                                let k = if matches!(h.events[k].action, Save { .. }) {
                                    let [Input::From(read), _] = args.as_slice() else {
                                        bail!("missing target of update")
                                    };
                                    ensure!(
                                        pos == 1
                                            && *read == i - 1
                                            && matches!(
                                                h.events[*read].action,
                                                Read {
                                                    mode: Mode::Update,
                                                    ..
                                                } | Load { implicit: true, .. }
                                            ),
                                        "choice outside a built-in update"
                                    );
                                    let Some(source) =
                                        results::update(&c, h, k, *read, kind, &mut seen)?
                                    else {
                                        continue;
                                    };
                                    source
                                } else {
                                    k
                                };
                                ensure!(seen.insert(k), "operator used an operand twice");
                                match h.events[k].action {
                                    Read {
                                        source,
                                        mode: Mode::Copy,
                                        ..
                                    } => {
                                        if let Some(slot) = member
                                            .required_reads
                                            .get(&(source.token.start, source.token.end))
                                        {
                                            ensure!(
                                                *slot == source.slot,
                                                "read of another binding"
                                            );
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
                                            Some(Write {target,input:Input::Computed(id), .. }) if *id==i && *target==source),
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
                // The borrow needs its column before the consuming
                // call. Keep it open until this value's destruction.
                Borrow {
                    source,
                    receipt,
                    access,
                } if source.slot >= f.bindings.len() => {
                    let (stmt, ty) = discards.peek().context("missing temporary statement")?;
                    let &(_, s) = temporary.get(&stmt.bounds()).context("missing temporary")?;
                    ensure!(
                        *ty == Kind::STRING && supply(f, h.events, *receipt)? == ty,
                        "wrong temporary type"
                    );
                    c.use_input(h, *receipt, Destination::Discard(s), &mut seen)?;
                    ensure!(
                        s == source.slot
                            && access.direct_shared()
                            && c.columns[s].kind == Kind::STRING
                            && borrowed.replace((*receipt, s)).is_none(),
                        "wrong temporary owner"
                    );
                }
                Call { args, path, .. } => {
                    if member.starts.contains(&path.bounds()) {
                        c.start_sign(h, i)?;
                    }
                    let mut previous = None;
                    let mut previous_path = None;
                    for arg in args {
                        let (Input::From(k) | Input::Computed(k)) = arg else {
                            continue;
                        };
                        ensure!(
                            *k < i && previous.is_none_or(|p| p < *k),
                            "call operands outside event order"
                        );
                        previous = Some(*k);
                        if let Input::From(k) = arg {
                            if let Lend { value, .. } = h.events[*k].action {
                                if scalar(temporary_type(h.events, value)?) {
                                    ensure!(seen.insert(*k), "reused private address");
                                    continue;
                                }
                            }
                            if matches!(h.events[*k].action, Save { .. }) {
                                results::argument(file, &mut c, h, *k, i, &mut seen)?;
                            } else {
                                c.use_input(h, *k, Destination::Argument(i), &mut seen)?;
                            }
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
                                    let claim = Claim::Release {
                                        arguments: None,
                                        issued: vec![],

                                        access,
                                        owner: col.label.clone(),
                                        why: EndCause::Call(name),
                                        still: None,
                                    };
                                    let word = Sentence::event(end, claim, *path).to(Some(site));
                                    let row = h.events[end].row;
                                    col.add(end, row, word.clone(), col.full);
                                    c.groups.insert(Fact::Event(end), Fact::Event(end));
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
                                                    sign: None
                                                }
                                            )
                                            .is_none(),
                                        "reused activation"
                                    );
                                }
                            }
                            if let Call { path, .. } = h.events[*k].action {
                                // Only direct suppliers are siblings. The
                                // nested calls *within* one argument can be
                                // written in the reverse of execution order.
                                ensure!(
                                    previous_path.is_none_or(|byte| byte < path.start),
                                    "call operands outside source order"
                                );
                                previous_path = Some(path.start);
                            }
                        } else {
                            Self::calculated(h, *k, i, &mut seen)?;
                        }
                    }
                }
                Build { .. } => c.fields(file, h, i, &mut seen)?,
                Save { choice, .. } => {
                    // Other operands are checked when the call or update
                    // consumes them. No unconsumed Save is permitted.
                    if let Some(place) = results::find(places, *choice) {
                        place.receive(&mut c, h, i, &mut seen)?;
                    }
                }
                Write { target, input, .. } | Store { target, input, .. } => {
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
                                && target.token == f.bindings[slot].token
                                && matches!(e.action, Write { .. })
                                && e.arm_value.is_none()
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
                            .with_sites(site);
                            col.add(i, row, word, col.full)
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
                            let (claim, place) = if b.ty.is_reference() && b.ty != Kind::STR {
                                ensure!(
                                    b.ty.literal_address() && *input == Input::Constant,
                                    "wrong constant reference"
                                );
                                let Write { rhs, .. } = e.action else {
                                    bail!("address through a pointer")
                                };
                                (Claim::ConstantReference(b.label.clone()), rhs)
                            } else {
                                (Claim::Assigned(b.label.clone(), b.ty.clone()), target.token)
                            };
                            let word = Sentence::event(i, claim, e.arm_value.unwrap_or(place))
                                .to(Some(target.token));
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
                    let (at, ty) = discards.next().context("missing statement")?;
                    ensure!(kind == ty && row == at.last, "wrong discarded value");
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
                        // The call already owes the reference sign. The
                        // explicit discard consumes it at the semicolon.
                        Call {
                            result: Kind::Mutable(_),
                            ..
                        } => {
                            ensure!(
                                c.unused.contains(&id) && c.results.contains_key(&id),
                                "unaccounted mutable result"
                            );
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
                                    word,
                                },
                            );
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
                Lend { value, site, .. } => {
                    let &(_, column) = temporary.get(&site.bounds()).context("unseen temporary")?;
                    c.use_input(h, *value, Destination::Discard(column), &mut seen)?;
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
                    let n = s + 1 + temporary.len() - c.columns.len();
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
                    Cause::Exit(_) => {} // charged to the closing brace in Basis
                    Cause::Test { turn, .. } => {
                        ensure!(dropped_tests.insert(turn), "duplicate temporary drop")
                    }
                    Cause::Discard => {
                        let (stmt, ty) = discards.next().context("missing statement")?;
                        let &(n, s) = temporary.get(&stmt.bounds()).context("missing temporary")?;
                        let kind = supply(f, h.events, *value)?;
                        ensure!(kind == ty && drops(kind), "wrong temporary type");
                        if let Some(prior) = borrowed.take() {
                            ensure!(prior == (*value, s), "wrong temporary dropped");
                        } else {
                            c.use_input(h, *value, Destination::Discard(s), &mut seen)?;
                        }
                        let token = end_token(file, *stmt, ";")?;
                        let word = Sentence::event(i, Claim::TemporaryEnd(kind.clone(), n), token);
                        c.columns[s].close(i, row, vec![word], Some(i));
                    }
                },
                Return {
                    input: Input::From(k),
                } => {
                    let written = f.body.result().and_then(|e| {
                        let (value, slice) = match &e.form {
                            written::Form::Slice(v) => (&v.form, true),
                            other => (other, false),
                        };
                        match value {
                            written::Form::FieldAddress { source, field } => {
                                Some((source, field, slice))
                            }
                            _ => None,
                        }
                    });
                    let supplied = match &h.events[*k].action {
                        Read {
                            source,
                            mode: Mode::Field(field),
                            ..
                        } => Some((source, field, h.shared.slices.contains(k))),
                        _ => None,
                    };
                    ensure!(supplied == written, "returned field");
                    if let Read {
                        source,
                        mode: Mode::Share,
                        ..
                    } = h.events[*k].action
                    {
                        if !h.shared.slices.contains(k) {
                            ensure!(
                                f.bindings[source.slot].ty == f.result,
                                "changed shared return"
                            );
                        }
                    }
                    c.use_input(h, *k, Destination::Return, &mut seen)?
                }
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
                            let link = literals::result(file, at, &h.constants)?;
                            ensure!(link.first == row, "literal return date");
                            if let Some(site) = e.arm_value {
                                ensure!(
                                    literals::result(file, site, &h.constants)? == link,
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
                            sign: None,
                            row,
                            from: Subject::Literal,
                            to: Subject::Caller,
                            moves: false,
                            word: Sentence::event(i, Claim::Return(f.result.clone()), token),
                        },
                    );
                }
                Mention {
                    source,
                    pattern,
                    receipt,
                    ..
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
                        pointer_moves: matches!(col.kind, Kind::Mutable(_)),
                    };
                    let word = Sentence::event(i, claim, source.token).to(Some(*pattern));
                    let after = if receipt.is_none() {
                        Access::None
                    } else {
                        col.full
                    };
                    col.add(i, row, word, after);
                }
                Retire { .. }
                | Inspect { .. }
                | InspectResult { .. }
                | PrepareList { .. }
                | Complete { .. } => {}
                Read { .. } | Borrow { .. } | Load { .. } => {} // charged to the consumer, if any
            }
        }
        ensure!(
            borrowed.is_none()
                && literal.is_none()
                && replacement.is_none()
                && discards.next().is_none(),
            "unused destructor"
        );
        // A test consumes its operand, including a direct read which
        // would otherwise look like an unused copy.
        for (n, turn) in h.turns.iter().enumerate() {
            let logical = matches!(turn.fork.arms[0].label, Label::Right(_));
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
                            let claim = if logical {
                                ensure!(
                                    *kind == Kind::Value(Ground::Bool),
                                    "non-Boolean left side"
                                );
                                let Some(&slot) = member
                                    .required_reads
                                    .get(&(source.token.start, source.token.end))
                                else {
                                    continue;
                                };
                                ensure!(slot == source.slot, "wrong Boolean slot");
                                Claim::Read(col.label.clone())
                            } else {
                                Claim::Test(col.label.clone())
                            };
                            col.add(
                                k,
                                h.events[k].row,
                                Sentence::event(k, claim, source.token),
                                col.full,
                            );
                        }
                        Load {
                            source,
                            result,
                            implicit: false,
                            direct: None,
                            ..
                        } => {
                            let test = turn.fork.test;
                            ensure!(
                                scalar(result)
                                    && if logical {
                                        turn.fork.extent.start <= source.token.start
                                            && source.token.end <= test.start
                                    } else {
                                        test.start <= source.token.start
                                            && source.token.end <= test.end
                                    },
                                "wrong read for test"
                            );
                            c.load(
                                h,
                                k,
                                if logical {
                                    ReadFor::Calculation
                                } else {
                                    ReadFor::Test
                                },
                                None,
                            )?;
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
                Load {
                    implicit: false,
                    result,
                    ..
                } if scalar(result) => c.load(h, id, ReadFor::Unused, None)?,
                Load { .. } => bail!("indirect read without a consumer"),
                Borrow { .. } | Lend { .. } => bail!("borrow without a consumer"),
                Read { .. } => bail!("move without a consumer"),
                Build { .. } => bail!("construction without a consumer"),
                Save { .. } => bail!("result without a consumer"),
                Call {
                    result: Kind::Shared(_),
                    ..
                } => {
                    ensure!(c.unused.contains(&id), "missing recipient");
                    // Determine the sign after checking the loan ends.
                }
                Call { result, .. } if !scalar(result) => bail!("result without a consumer"),
                _ => {}
            }
        }
        let mut survivors = c.loans(file, member, h, grid)?;
        c.unused_signs(h)?;
        for end in &h.closes {
            let brace = end_token(file, end.block, "}")?;
            for &s in &end.slots {
                let b = &f.bindings[s];
                let destruction = h.destruction[s];
                let why = match h.exit[s] {
                    State::Moved(id) => Exit::Moved(h.moved(id)?),
                    State::Full(_) if destruction.is_some() => Exit::Dropped,
                    State::Full(_) | State::Empty => Exit::Plain,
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
            col.changes
                .sort_by_key(|change| position(h, &c.release_rank, change));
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
        c.statements(file, f, h)?;
        c.check_sentences(file, grid, f, h, &member.reads_through, &member.visits)?;
        Ok(c)
    }
}
