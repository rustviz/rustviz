//! Obligations, computed from consumers. A write, argument, return
//! or discard names the exact value it consumes. Look up its producer
//! there. In particular a delayed argument never reads the slot again.
//! This pass uses no x or y coordinates and no proposed sign or dot.
mod addresses;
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
mod parts;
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
        Alternative, BorrowKind, Change as Why, Exit, Ground, Hidden, Pointee, ReadFor, Referent,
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

impl Change {
    /// The dereference is a property of this change, on this
    /// column. A release at the same operation does not carry it.
    pub fn through(
        &self,
        h: &Facts<'_>,
        places: &crate::steps::groups::Groups,
        slot: Slot,
    ) -> bool {
        if !matches!(self.words[0].fact, Fact::Event(_)) {
            return false;
        }
        match &h.events[self.order].action {
            Action::Load { source, field, .. }
            | Action::Store {
                target: source,
                field,
                ..
            } => places.column(source.subject(field.as_ref())) == slot,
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
    pub kind: Kind,
    pub label: String,
    pub title: Vec<Sentence>,
    pub scope: Option<(Site, Sentence)>,
    pub changes: Vec<Change>,
    pub intervals: Vec<Interval>,
    pub shadows: Vec<(Site, Option<Site>)>,
    // The row of a change's dot and that of the change, if they
    // differ. The join has a fact but offers no edit.
    pub unsettled: Vec<(usize, usize)>,
    pub full: Access,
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
    pub places: crate::steps::groups::Groups,
    replacing: BTreeMap<Id, Vec<String>>,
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
    matches!(
        behaviour(ty),
        Behaviour::MoveWithDrop | Behaviour::Destructor
    )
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

// Recover the kind of inspection from the tested alternatives.
fn tag_test(turn: &history::Turn) -> bool {
    matches!(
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
    )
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

// Read the containing turns directly from their half-open
// intervals. Even a turn with no events has an entrance.
fn alternative(
    h: &Facts<'_>,
    peers: &[Facts<'_>],
    reads_through: &[Vec<usize>],
    point: (Id, usize),
    line: usize,
    names: impl Iterator<Item = Slot> + Clone,
) -> Option<Alternative> {
    let t = h.turns.iter().rev().find(|t| {
        (t.start, t.fork.test.end) <= point
            && point < (t.end, t.fork.extent.end)
            && peers.iter().zip(reads_through).any(|(h, reads)| {
                names.clone().any(|s| reads[s] > line)
                    && h.turns
                        .iter()
                        .any(|p| p.fork.extent == t.fork.extent && p.arm != t.arm)
            })
    })?;
    Some(
        if matches!(t.fork.arms[0].label, history::Label::Case { .. }) {
            Alternative::Arm
        } else {
            Alternative::Branch
        },
    )
}

fn position(h: &Facts<'_>, rank: &[usize], d: &Change) -> ((Id, usize), Option<usize>) {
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
        let field = h.events[write].action.destination_field();
        let (col, name, kind) = self.operand(p, field);
        let col = &mut self.columns[col];
        if h.indirect.contains_key(&write) {
            col.changes.push(Change {
                order: write,
                row,
                words: vec![word],
                destruction: drop,
                after: Some(col.full),
            });
        } else {
            let old = drop.map(|d| {
                let claim = match self.replacing.get(&d) {
                    Some(fields) => Claim::ReplacedParts(fields.clone()),
                    None => Claim::Replaced(name, kind),
                };
                (
                    d,
                    Sentence::event(d, claim, p.token).to(field.map(|s| s.token)),
                )
            });
            col.install(write, row, word, old);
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
                        Mode::Update | Mode::Discriminant => false,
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
            Destination::Saving(r) => (Slot(r.slot), Some(r.anchor)),
            Destination::Binding(_, p, _) => {
                (Slot(self.places.column(p.subject(written))), Some(p.token))
            }
            Destination::Return => (Caller, None),
        };
        let name = match to {
            Destination::Binding(_, p, _) => self.operand(p, written).1,
            _ => self.name(dest).to_owned(),
        };
        let target = if let Destination::Saving(r) = to {
            To::Named(format!("the result of the {} expression", r.keyword))
        } else if dest == Caller {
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
        let word = if dest == Caller
            && matches!(
                e.action,
                Action::Read {
                    mode: Mode::Share,
                    field: Some(_),
                    ..
                }
            ) {
            ensure!(!moves && matches!(from, Slot(_)), "wrong getter");
            Sentence::event(
                id,
                Claim::FieldBorrow {
                    place: who,
                    as_slice: h.shared.slices.contains(&id),
                },
                origin,
            )
            .to(field.map(|s| s.token))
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
                    (Action::Read { .. }, Slot(s)) => (
                        field.map_or(&self.columns[s].kind, |f| &f.ty).clone(),
                        WriteFrom::Binding(who),
                    ),
                    _ => bail!("unsupported indirect input"),
                };
                ensure!(takes(&ty) == moves, "wrong transfer to pointee");
                Claim::IndirectWrite(p.clone(), ty, src)
            } else if let Some((p, _)) = source {
                Claim::IndirectRead(p.clone(), ReadFor::Transfer(target))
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
                                slice: h.shared.slices.contains(&id),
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
                                closes: h.shared.ends.iter().find(|e| e.issue == id).is_some_and(
                                    |end| {
                                        end.last().is_some_and(|u| {
                                            u.after < i && matches!(u.by, Holder::Storage { .. })
                                        })
                                    },
                                ),
                                weakened: h.shared.forwarded.get(&id).is_some_and(|steps| {
                                    steps.iter().any(|s| s.kind == BorrowKind::Shared)
                                }),
                                access: access.named(field.is_some()),
                                joined: false,
                                still: None,
                                field: field.map(|_| who.clone()),
                                owner: selection
                                    .map_or(who, |(p, _)| self.columns[p.slot].label.clone()),
                                call: self.name(dest).into(),
                            }
                        }
                        Caller => {
                            ensure!(h.shared.returned == Some(id), "wrong loan to the caller");
                            Claim::ReturnBorrow(who)
                        }
                        _ => bail!("borrow without receiver"),
                    },
                    (Slot(_), false)
                        if field.is_some()
                            && matches!(
                                e.action,
                                Action::Read {
                                    mode: Mode::Share,
                                    ..
                                }
                            ) =>
                    {
                        let (p, selected) = selection.context("absent field")?;
                        let Kind::Value(t) = &selected.ty else {
                            bail!("non-ground field")
                        };
                        ensure!(
                            matches!(self.columns[p.slot].kind, Kind::Shared(_))
                                && !h.shared.loans.contains_key(&id),
                            "wrong shared projection"
                        );
                        let slice = h.shared.slices.contains(&id);
                        match dest {
                            Slot(q) => {
                                let ty = if slice {
                                    Kind::STR
                                } else {
                                    Kind::Shared(t.clone())
                                };
                                ensure!(self.columns[q].kind == ty, "changed shared field type");
                                Claim::Borrow {
                                    slice,
                                    access: history::Access::SHARED,
                                    weakened: false,
                                    owner: who,
                                    name,
                                }
                            }
                            Call(i) => {
                                ensure!(
                                    matches!(&h.events[i].action,Action::Call{args,..} if args.iter().any(|a|a.address(h.events)==&Input::From(id))),
                                    "wrong field argument"
                                );
                                Claim::CallBorrow {
                                    argument: Self::borrow_input(h, i, id)?,
                                    as_slice: slice,
                                    result: None,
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
                    }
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
                            Call(i) if self.subscripts.contains(&i) => Claim::IndexThrough {
                                name: who,
                                index: self.calls[&i].0.clone(),
                            },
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
                        } else {
                            Claim::Copy(who, target)
                        }
                    }
                    (Slot(_), false) => Claim::Copy(who, target),
                    (Call(_), _) => {
                        let Action::Call { result, .. } = &e.action else {
                            bail!("missing result")
                        };
                        if matches!(to,Destination::Binding(_,p,_) if h.f.bindings[p.slot].result_subject())
                        {
                            Claim::SubjectCall(
                                who,
                                result.clone(),
                                matches!(dest,Slot(s) if self.omitted.contains(&s)),
                            )
                        } else if !scalar(result) {
                            Claim::Result(who, result.clone(), target)
                        } else {
                            match dest {
                                Call(_) => return Ok(()), // directly forwarded scalar
                                Caller if *result == Kind::Value(Ground::Unit) => return Ok(()),
                                Caller => Claim::Return(result.clone()),
                                Slot(_) if matches!(to, Destination::Saving(..)) => {
                                    results::provides(h, origin, result, None)?
                                }
                                _ => Claim::Assigned(name, result.clone()),
                            }
                        }
                    }
                    _ => bail!("unexpected producer"),
                }
            };
            Sentence::event(id, claim, origin)
                .to(field.map(|s| s.token))
                .to(token)
                .to(written.map(|s| s.token))
                .with_sites(source.map_or(&[], |p| p.1.as_slice()))
                .with_sites(indirect.map_or(&[], |p| p.1.as_slice()))
        };
        if let Slot(s) = dest {
            if self.omitted.contains(&s) && h.f.bindings[s].result_subject() {
                ensure!(
                    matches!(to,Destination::Binding(w,p,None) if w==id+1 && p.token==h.f.bindings[s].token)
                        && matches!(e.action, Action::Call { .. })
                        && self
                            .free
                            .insert(
                                id,
                                FreeSign {
                                    call: id,
                                    row,
                                    word
                                }
                            )
                            .is_none(),
                    "invalid tested call result"
                );
                return Ok(());
            }
            if h.f.test_address(s) {
                // A private receipt is due once, together with its
                // inspection. The ordinary operand checks above still apply.
                ensure!(
                    matches!(to, Destination::Binding(_, _, None))
                        && matches!(
                            e.action,
                            Action::Borrow { .. }
                                | Action::Read {
                                    mode: Mode::Share,
                                    ..
                                }
                        )
                        && reference(&self.columns[s].kind),
                    "invalid test installation"
                );
                return Ok(());
            }
        }
        let (from, word, moves) = if matches!(from,Slot(s) if h.f.test_address(s)) {
            self.borrowed_input(h, id, &to)?
        } else {
            (from, word, moves)
        };
        if let Slot(s) = from {
            if self.omitted.contains(&s) && h.f.bindings[s].result_subject() {
                let Destination::Binding(write, p, None) = to else {
                    bail!("missing pattern receiver")
                };
                ensure!(
                    h.result_receipt(id, s)? == (write, p),
                    "wrong recipient of a result"
                );
                self.accept(h, write, p, None, word);
                return Ok(());
            }
        }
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
                    if h.shared.returned == Some(id) && matches!(dest, Call(_)) {
                        Access::Read
                    } else if moves || h.shared.returned == Some(id) {
                        Access::None
                    } else {
                        col.full
                    },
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
            id,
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
            let same = f
                .bindings
                .iter()
                .filter(|v| v.name == b.name && (!b.result_subject() || v.spelling == b.spelling));
            // The listing reader has checked this spelling against
            // the compiler symbol, edition and declaration token.
            let mut label = b.spelling.clone();
            if b.test_address() || same.clone().count() > 1 {
                let rank = same.filter(|v| v.token.start <= b.token.start).count();
                label.push_str(&speech::number(rank));
            }
            ensure!(label == b.label, "wrong declaration number");
            let mut title = if self.omitted.contains(&slot) {
                vec![]
            } else if b.result_subject() {
                vec![Sentence::at(
                    Fact::Heading(slot),
                    Claim::SubjectHeading(label.clone(), b.ty.clone()),
                    b.token,
                )]
            } else {
                vec![Sentence::at(
                    Fact::Heading(slot),
                    Claim::Heading(label.clone(), b.ty.clone()),
                    b.token,
                )]
            };
            if b.subject.is_none() && !b.mutable {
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
                        && b.subject.is_none()
                        && v.name == b.name
                        && b.declared.end <= v.declared.start
                        && v.declared.end < b.scope.end
                })
                .map(|(v, _)| (v.declared, (v.scope.end < b.scope.end).then_some(v.scope)))
                .collect();
            // The two compiler walks have agreed on the end of this
            // declaration. Require the actual terminator on the page.
            let scope = if b.subject.is_some()
                || slot < f.parameters
                || b.declared.last == b.declared.first
            {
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
                    c.marks(k)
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
                            .find(|c| c.marks(k))
                            .context("missing shared borrow dot")?;
                        rows.push((source.date().first, dot.row));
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
                            rows.push((source.date().first, e.row))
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
                    let Some(last) = end.last().map(|u| &h.events[u.after]) else {
                        continue;
                    };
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
                        rows.push((source.date().first, e.row));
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
        c.field_headings(f)?;
        c.replacements(f, h)?;
        c.columns.extend(
            places
                .iter()
                .filter(|r| r.slot >= member.places.named())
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
        let mut temporary = BTreeMap::new();
        for (at, kind) in &f.discards {
            if !drops(kind) {
                continue;
            }
            let n = temporary.len() + 1;
            temporary.insert(at.bounds(), (n, c.columns.len()));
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
                                        let field = h.events[k].action.selection().map(|(_, s)| s);
                                        let (s, name, ty) = c.operand(source, field);
                                        let required = member
                                            .required_reads
                                            .get(&(source.token.start, source.token.end));
                                        ensure!(
                                            required.is_none_or(|slot| *slot == source.slot),
                                            "read of another binding"
                                        );
                                        if field.is_some() || required.is_some() {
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
                                                && matches!(dest.action, Write{target,input:Input::Computed(id),..}|WriteField{target,input:Input::Computed(id),..} if id==i && target==source)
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
                // The borrow needs its column before the consuming
                // call. Keep it open until this value's destruction.
                Borrow {
                    source,
                    receipt,
                    access,
                    field: None,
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
                Call { args, .. } => {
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
                            if matches!(h.events[*k].action, Save { .. }) {
                                results::argument(&mut c, h, *k, i, &mut seen)?;
                            } else {
                                c.use_input(h, *k, Destination::Argument(i), &mut seen)?;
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
                Build { .. } => c.fields(h, i, &mut seen)?,
                Save { choice, .. } => {
                    // Other operands are checked when the call or update
                    // consumes them. No unconsumed Save is permitted.
                    if let Some(place) = results::find(places, *choice) {
                        place.receive(&mut c, h, i, &mut seen)?;
                    }
                }
                Write { target, input, .. }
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
                                k < i
                                    && match &h.events[k].action {
                                        Save { result, .. } => result == &field.ty,
                                        _ => supply(f, h.events, k)? == &field.ty,
                                    },
                                "wrong field supplier"
                            );
                        }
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
                            .with_sites(site);
                            col.add(i, row, word, col.full)
                        }
                        Input::Constant | Input::Computed(_) => {
                            let field = e.action.destination_field();
                            let (col, name, ty) = c.operand(*target, field);
                            if let Input::Computed(k) = *input {
                                let (produced, site) = Self::calculated(h, k, i, &mut seen)?;
                                ensure!(
                                    produced == ty && e.arm_value.is_none_or(|v| v == site),
                                    "wrong calculation recipient"
                                );
                            }
                            let word = Sentence::event(
                                i,
                                Claim::Assigned(name, ty),
                                e.arm_value.unwrap_or(target.token),
                            )
                            .to(Some(target.token))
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
                    let (at, ty) = discards.next().context("missing statement")?;
                    ensure!(kind == ty && row == at.last, "wrong discarded value");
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
                    // The occurrence check in blocks already compared
                    // the complete selection with this particular tail.
                    if let Read {
                        source,
                        mode: Mode::Share,
                        ref field,
                        ..
                    } = h.events[*k].action
                    {
                        let promised = if h.shared.slices.contains(k) {
                            Kind::STR
                        } else if let Some(selected) = field {
                            let Kind::Value(t) = &selected.ty else {
                                bail!("non-ground field")
                            };
                            Kind::Shared(t.clone())
                        } else {
                            f.bindings[source.slot].ty.clone()
                        };
                        ensure!(promised == f.result, "changed shared return");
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
                        source.date().first == row
                            && ((source.token.end <= pattern.start
                                && file.snippet(*pattern) == "_")
                                || pattern.end <= source.token.start
                                    && pattern.start < pattern.end),
                        "wrong subject of a mention"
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
                Retire { .. } | Inspect { .. } | Complete { .. } => {}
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
            match turn.input {
                Input::From(k) => {
                    ensure!(k < turn.start && seen.insert(k), "reused test value");
                    match &h.events[k].action {
                        Read {
                            source,
                            mode,
                            field,
                            ..
                        } => {
                            let (column, name, kind) = c.operand(*source, field.as_ref());
                            let kind = &kind;
                            let tag = tag_test(turn);
                            ensure!(
                                if tag {
                                    *mode == Mode::Discriminant && whole(kind)
                                } else {
                                    *mode == Mode::Copy && !whole(kind) && !takes(kind)
                                },
                                "wrong kind of test read"
                            );
                            if c.omitted.contains(&column) {
                                let b = &f.bindings[column];
                                ensure!(
                                    b.result_subject()
                                        && b.subject == Some(turn.fork.test)
                                        && b.token == source.token
                                        && field.is_none(),
                                    "wrong collapsed inspection"
                                );
                                continue;
                            }
                            let col = &mut c.columns[column];
                            let claim = Claim::Test(name);
                            col.add(
                                k,
                                h.events[k].row,
                                Sentence::event(k, claim, source.token)
                                    .to(field.as_ref().map(|s| s.token)),
                                col.full,
                            );
                        }
                        Load {
                            source,
                            receipt,
                            result,
                            implicit: false,
                            direct: None,
                            ..
                        } => {
                            let test = turn.fork.test;
                            let tag = tag_test(turn);
                            ensure!(
                                (if tag {
                                    matches!(result, Kind::Value(Ground::Whole(_)))
                                } else {
                                    scalar(result)
                                }) && test.start <= source.token.start
                                    && source.token.end <= test.end,
                                "wrong read for test"
                            );
                            if f.test_address(source.slot) {
                                ensure!(
                                    source.receiver.is_none()
                                        && f.bindings[source.slot].subject == Some(test),
                                    "different operand of borrowed test"
                                );
                                c.read_borrowed(h, k, *receipt, source.token)?;
                                continue;
                            }
                            c.load(
                                h,
                                k,
                                if tag {
                                    ReadFor::Discriminant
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
        c.remainders(f, h)?;
        let mut survivors = c.loans(file, member, h, grid)?;
        c.unused_signs(h)?;
        for end in &h.closes {
            let brace = if end.arm {
                grid.ending(end.block)?
            } else {
                end_token(file, end.block, "}")?
            };
            for &s in &end.slots {
                let b = &f.bindings[s];
                ensure!(b.scope == end.block && brace == b.last, "wrong scope end");
                let destruction = h.destruction[s];
                if c.omitted.contains(&s) {
                    ensure!(
                        b.subject.is_some()
                            && destruction.is_none()
                            && (!b.test_address() || !drops(&b.ty)),
                        "missing destruction of tested value"
                    );
                    survivors.remove(&s);
                    continue;
                }
                let why = match h.exit[s] {
                    State::Moved(id) => Exit::Moved(h.moved(id)?),
                    State::Partial(receipt) => {
                        let paid = destruction.map(|id| {
                            let Action::Drop { value, .. } = h.events[id].action else {
                                unreachable!()
                            };
                            (id, value)
                        });
                        Self::partial_exit(f, h, s, receipt, paid)?.0
                    }
                    State::Full(_) if destruction.is_some() => Exit::Dropped,
                    State::Full(_) | State::Empty => Exit::Plain,
                };
                let word = Sentence::at(
                    Fact::End(s),
                    Claim::Leaves(crate::steps::audit::departing(b).into(), b.ty.clone(), why),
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
