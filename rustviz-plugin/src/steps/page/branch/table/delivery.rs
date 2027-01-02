//! Give every operand its actual consumer. A consumer and its
//! supplier can have different domains. A suspended delivery has
//! one written destination, even when supplied from several arms.
use super::*;
use crate::steps::written::Place;
use history::{Cause, Element, Input, Mode, State};
use position::Span;

#[derive(Clone, Copy, Debug)]
pub(super) enum Use {
    Write(Id, Place),
    Call(Id),
    Selected(Id),
    Build(Id, usize),
    Save(Span),
    Test(Span),
    Calculation,
    Caller,
    /// Keyed by the lending event or by the discard of an unused
    /// result. One loan can have different destruction sites.
    Temporary(Id),
    Unused,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Apart {
    // A mutable pointer handed out of a block. The close
    // belongs to both explanations, even on a single line.
    Block,
    // Two distinct dates, or an intervening end or star.
    Assignment,
}

// The dashed or solid arrow on an arm dates the supply. A common
// adjustment can put the actual installation after the join. Keep
// that later date in the history, including for the end of a loan.
pub(super) fn receipt_row(file: &File, h: &History, id: Id) -> usize {
    let e = &h.events[id];
    let Some(leaf) = e.arm_value else {
        return e.row;
    };
    let input = match &e.action {
        Action::Write { input, .. } if h.shared.references.contains_key(&id) => input,
        Action::Save {
            input: input @ Input::Constant,
            result,
            ..
        } if result.is_reference() => input,
        _ => return e.row,
    };
    match input {
        Input::From(k) => h.events[*k].row,
        Input::Constant => {
            use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
            let mut at = leaf.start;
            for t in tokenize(file.snippet(leaf), FrontmatterAllowed::No) {
                let end = at + t.len as usize;
                if matches!(t.kind, TokenKind::Literal { .. } | TokenKind::And) {
                    return file.range(at, end).unwrap().first;
                }
                at = end;
            }
            unreachable!("missing literal input")
        }
        Input::Computed(_) => unreachable!("calculated address"),
    }
}

#[derive(Default)]
pub(super) struct Deliveries {
    pub consumers: Vec<Vec<Use>>,
    /// None is an immutable constant, which has no local version.
    pub objects: BTreeMap<Date, BTreeMap<Option<Slot>, On<Option<Id>>>>,
    pub results: BTreeMap<Span, Waiting>,
    // A horizontal arrow commits both columns at one height.
    // A split needs one dot for each of the two acts.
    pub apart: BTreeMap<Date, Apart>,
    // Binding receiving a whole product in uninterrupted steps.
    pub fresh: BTreeMap<Date, Slot>,
}

pub(super) struct Waiting {
    pub target: Place,
    pub through: bool,
    pub occupied: Ways,
    pub assignments: BTreeMap<Date, On<Id>>,
}

impl Waiting {
    pub fn alone(&self) -> bool {
        self.through || self.occupied != 0 || !self.assignments.is_empty()
    }

    // An empty slot can stand for the result only if no
    // installation inside the choice needs that column too.
    fn observe(&mut self, t: &Table<'_>, row: Row, k: Id, choice: Site) -> Result<()> {
        use Action::*;
        let h = t.history(row);
        let mut state = State::Empty;
        for (i, e) in h.events[..k].iter().enumerate() {
            match e.action {
                Enter { slot } if slot == self.target.slot => state = State::Full(i),
                Empty { slot } if slot == self.target.slot => state = State::Empty,
                Write { target, .. } if target.slot == self.target.slot => {
                    if i < t.arrivals[row.0].first || target.token.start < choice.start {
                        state = State::Full(i);
                    } else {
                        let date = t.date(row, Local::Event(i))?;
                        self.assignments.entry(date).or_default().put(row, i)?;
                    }
                }
                Read {
                    source,
                    mode: Mode::Move,
                    ..
                } if source.slot == self.target.slot
                    && (i < t.arrivals[row.0].first || source.token.start < choice.start) =>
                {
                    state = State::Moved(i);
                }
                _ => {}
            }
        }
        if matches!(state, State::Full(_)) {
            self.occupied |= row.bit();
        }
        Ok(())
    }
}

impl Deliveries {
    // With a temporary receiver, completing a unit call can
    // precede both the temporary's drop and the block result.
    // The binding has a value only at the actual installation.
    pub fn delayed_unit(&self, row: Row, h: &History, id: Id) -> bool {
        matches!(
            h.events[id].action,
            Action::Call {
                result: crate::steps::Kind::UNIT,
                ..
            }
        ) && matches!(self.consumers[row.0][id],Use::Write(w,_) if id+1<w)
    }

    // A result sign names the supplier at delivery. It has
    // no continuing column to update at the earlier use.
    pub fn product_row(&self, row: Row, h: &History, id: Id) -> usize {
        match self.consumers[row.0][id] {
            // The arm gives the address, even if a later adjustment
            // is needed before the reference is installed.
            Use::Write(w, _)
                if h.events[w].arm_value.is_some() && h.shared.references.contains_key(&w) =>
            {
                h.events[id].row
            }
            Use::Write(w, _) => h.events[w].row,
            _ => h.events[id].row,
        }
    }

    pub fn collect(file: &File, f: &Function, t: &Table<'_>) -> Result<Self> {
        use Action::*;
        let mut d = Self::default();
        for (row, a) in t.rows() {
            let h = a.history;
            let mut to = vec![Use::Unused; h.events.len()];
            for turn in &h.turns {
                if let Input::From(k) = turn.input {
                    to[k] = if matches!(turn.fork.arms[0].label, history::Label::Right(_)) {
                        Use::Calculation
                    } else {
                        Use::Test(turn.fork.extent.into())
                    };
                }
            }
            for (i, e) in h.events.iter().enumerate().skip(a.first) {
                if matches!(e.action, Load { .. } | Store { .. }) {
                    let at = t.date(row, Local::Event(i))?;
                    let object = h.shared.contents.get(&i);
                    ensure!(
                        object.is_some()
                            || matches!(e.action,Load{receipt,..} if h.shared.references[&receipt].origin==history::Origin::Literal),
                        "missing contents"
                    );
                    d.objects
                        .entry(at)
                        .or_default()
                        .entry(object.map(|c| c.root))
                        .or_default()
                        .put(row, object.map(|c| c.since))?;
                }
                match &e.action {
                    Compute { args, .. } => {
                        for arg in args {
                            if let Input::From(k) = *arg {
                                to[k] = Use::Calculation;
                                if let Save {
                                    input: Input::From(p),
                                    ..
                                } = h.events[k].action
                                {
                                    to[p] = Use::Calculation;
                                }
                            }
                        }
                    }
                    Call { args, .. } => {
                        for arg in args {
                            if let Input::From(k) = *arg {
                                to[k] = Use::Call(i);
                                if let Save {
                                    input: Input::From(p),
                                    ..
                                } = h.events[k].action
                                {
                                    to[p] = Use::Selected(i);
                                }
                            }
                        }
                    }
                    Build { fields, .. } => {
                        for (n, field) in fields.iter().enumerate() {
                            if let Element::Produced(k) = field.element {
                                // A selected transfer already has its own date.
                                // Otherwise the save carries the literal or sum.
                                let supplier = match h.events[k].action {
                                    Save {
                                        input: Input::From(p),
                                        ..
                                    } => p,
                                    _ => k,
                                };
                                to[supplier] = Use::Build(i, n);
                            }
                        }
                    }
                    Save {
                        choice,
                        input: Input::From(k),
                        ..
                    } => to[*k] = Use::Save((*choice).into()),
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
                        to[*k] = Use::Write(i, *target);
                        if let Save { choice, .. } = h.events[*k].action {
                            let through = matches!(h.events[i].action, Store { .. });
                            let w = d.results.entry(choice.into()).or_insert_with(|| Waiting {
                                target: *target,
                                through,
                                occupied: 0,
                                assignments: BTreeMap::new(),
                            });
                            ensure!(
                                w.target == *target && w.through == through,
                                "different targets of one saved result"
                            );
                            if !through {
                                w.observe(t, row, *k, choice)?;
                            }
                        }
                    }
                    Return {
                        input: Input::From(k),
                    } => to[*k] = Use::Caller,
                    Drop {
                        value,
                        cause: Cause::Discard,
                    }
                    | Lend { value, .. } => to[*value] = Use::Temporary(i),
                    _ => {}
                }
            }
            // A read of a stored reference has no column. The brackets
            // carry the delivery to the read's own consumer. Resolve
            // this after the enclosing argument or field has its use.
            for (i, e) in h.events.iter().enumerate().skip(a.first) {
                if let Some(call) = e.action.reference_element() {
                    ensure!(matches!(to[call], Use::Calculation), "missing element read");
                    to[call] = std::mem::replace(&mut to[i], Use::Calculation);
                }
            }
            d.consumers.push(to);
        }

        for (date, c) in t.columns.iter().enumerate() {
            match c.position.role {
                Operation::Load(_) | Operation::Borrow(_) | Operation::Read(_) => {
                    for (r, &l) in c.visits.iter() {
                        let Local::Event(k) = l else { unreachable!() };
                        let h = t.history(r);
                        let Use::Write(write, target) = d.consumers[r.0][k] else {
                            continue;
                        };
                        let dest = &f.bindings[target.slot];
                        let item = &h.events[k];
                        let receipt = &h.events[write];
                        let separate = match item.action {
                            Read { .. } | Borrow { .. }
                                if dest.ty.is_mutable_reference()
                                    && target.token == dest.token
                                    && receipt.arm_value.is_none()
                                    && (k + 1 != write
                                        || item.row != receipt.row
                                        || h.departures().any(|c| c.cut == write)) =>
                            {
                                Apart::Block
                            }
                            _ if item.row != receipt_row(file, h, write) => Apart::Assignment,
                            Load {
                                source,
                                direct: None,
                                ..
                            } => {
                                let same = match receipt.action {
                                    Store { .. } => source.slot == target.slot,
                                    _ => d.objects[&date].contains_key(&Some(target.slot)),
                                };
                                if !same && !t.payments.ends.contains_key(&date) {
                                    continue;
                                }
                                Apart::Assignment
                            }
                            _ => continue,
                        };
                        ensure!(
                            *d.apart.entry(date).or_insert(separate) == separate,
                            "two kinds of delayed transfer at one supply"
                        );
                    }
                }
                Operation::Build(_) => {
                    if let Some(slot) = t.together(date, |_, h, l| {
                        let Local::Event(i) = l else { return None };
                        let Build {
                            site, ref fields, ..
                        } = h.events[i].action
                        else {
                            return None;
                        };
                        let Write {
                            target,
                            input: Input::From(k),
                            ..
                        } = h.events.get(i + 1)?.action
                        else {
                            return None;
                        };
                        if i != k || target.token != f.bindings[target.slot].token {
                            return None;
                        }
                        let mut next = i;
                        for item in fields.iter().rev() {
                            match item.element {
                                Element::Produced(j)
                                    if j + 1 == next
                                        && !matches!(h.events[j].action, Save { .. }) =>
                                {
                                    next = j
                                }
                                Element::Constant { cut, .. } if cut == next => {}
                                _ => return None,
                            }
                        }
                        let open = (next, usize::MAX)..(i, usize::MAX);
                        let clear = !h
                            .closes
                            .iter()
                            .any(|c| site.start <= c.block.start && c.block.end <= site.end)
                            && !h.gaps.iter().any(|g| next < g.cut && g.cut <= i + 1)
                            && !h.shared.ends.iter().any(|e| open.contains(&e.at(&h.turns)));
                        clear.then_some(target.slot)
                    }) {
                        d.fresh.insert(date, slot);
                    }
                }
                _ => {}
            }
        }
        Ok(d)
    }
}
