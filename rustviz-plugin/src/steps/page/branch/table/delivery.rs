//! Give every operand its actual consumer. A consumer and its
//! supplier can have different domains. A suspended delivery has
//! one written destination, even when supplied from several arms.
use super::super::Address;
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
    Discard(Id),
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
    use Action::Write;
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

#[derive(Default)]
pub(super) struct Deliveries {
    pub consumers: Vec<Vec<Use>>,
    pub projections: Vec<BTreeMap<Id, Projection>>,
    pub objects: BTreeMap<Date, BTreeMap<Address, On<Id>>>,
    pub results: BTreeMap<Span, Waiting>,
    // A horizontal arrow commits both columns at one height.
    // A split needs one dot for each of the two acts.
    pub apart: BTreeMap<Date, Apart>,
    // Binding receiving a whole product in uninterrupted steps.
    pub fresh: BTreeMap<Date, Slot>,
}

pub(super) struct Waiting {
    pub target: Place,
    pub field: Option<(Site, String)>,
    pub through: bool,
    pub occupied: Ways,
    pub assignments: BTreeMap<Date, On<Id>>,
}

impl Waiting {
    pub fn alone(&self) -> bool {
        self.through || self.field.is_some() || self.occupied != 0 || !self.assignments.is_empty()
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

// An enum can be opaque in the owner's inventory and opened
// only by a pattern on a pointer. Spell the path in the order
// of the actual selections, each on the type of its own input.
#[derive(Clone)]
pub(super) struct Projection {
    pub part: String,
    pub links: Vec<Site>,
    // Only the first selection can establish that a field is
    // denoted by the owner's written name. An input may since
    // have been moved, and a result has no stable owner name.
    pub named: bool,
}
fn paths(f: &Function, h: &History) -> Result<BTreeMap<Id, Projection>> {
    let mut names = BTreeMap::<Id, Projection>::new();
    for (&id, target) in &h.shared.targets {
        if target.path.is_empty() {
            continue;
        }
        let Action::Write { ref input, .. } = h.events[id].action else {
            bail!("missing address delivery")
        };
        let Input::From(k) = *input.address(&h.events) else {
            bail!("missing address input")
        };
        let (Action::Read {
            receipt,
            source,
            ref field,
            ..
        }
        | Action::Borrow {
            receipt,
            source,
            ref field,
            ..
        }) = h.events[k].action
        else {
            bail!("missing address selection")
        };
        let base = names.get(&receipt);
        let root = &f.bindings[target.root];
        let named = base.map_or_else(
            || {
                target.call.is_none()
                    && (!root.ty.is_reference() || !root.mutable && source.slot == target.root)
            },
            |p| p.named,
        );
        let part = extend(base.map(|p| &p.part), field.as_ref()).context("missing field name")?;
        let mut links = base.map_or_else(|| vec![root.token], |p| p.links.clone());
        if let Some(field) = field {
            links.extend([source.token, field.token]);
        }
        names.insert(id, Projection { part, links, named });
    }
    Ok(names)
}
fn extend(prefix: Option<&String>, field: Option<&history::Selection>) -> Option<String> {
    match (prefix, field) {
        (base, None) => base.cloned(),
        (None, Some(s)) => Some(s.spelling.clone()),
        (Some(base), Some(s)) => Some(crate::steps::words::part(base, &s.spelling)),
    }
}

impl Deliveries {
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

    // References can end for different reasons at the same call.
    // Record their destinations before collecting those payments.
    pub fn trace(f: &Function, t: &Table<'_>) -> Result<Self> {
        use Action::*;
        let mut d = Self::default();
        for (row, a) in t.rows() {
            let h = a.history;
            let names = paths(f, h)?;
            let mut to = vec![Use::Unused; h.events.len()];
            for turn in &h.turns {
                if let Input::From(k) = turn.input {
                    to[k] = Use::Test(turn.fork.extent.into());
                }
            }
            for (i, e) in h.events.iter().enumerate().skip(a.first) {
                if let Load {
                    receipt, ref field, ..
                }
                | Store {
                    receipt, ref field, ..
                } = e.action
                {
                    let at = t.date(row, Local::Event(i))?;
                    let contents = &h.shared.contents[&i];
                    let p = &contents.object;
                    let base = h
                        .shared
                        .targets
                        .get(&receipt)
                        .context("missing address at access")?;
                    ensure!(
                        *p == base.clone().select(field.as_ref()),
                        "different target at access"
                    );
                    let call = match p.call {
                        None => None,
                        Some(k) => {
                            let Call { path, .. } = h.events[k].action else {
                                bail!("missing supplying call")
                            };
                            Some(path.bounds())
                        }
                    };
                    let object = Address {
                        root: p.root,
                        call,
                        path: p.path.clone(),
                        part: extend(names.get(&receipt).map(|p| &p.part), field.as_ref()),
                    };
                    d.objects
                        .entry(at)
                        .or_default()
                        .entry(object)
                        .or_default()
                        .put(row, contents.since)?;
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
                                to[k] = Use::Build(i, n);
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
                        to[*k] = Use::Write(i, *target);
                        if let Save { choice, .. } = h.events[*k].action {
                            let through = matches!(h.events[i].action, Store { .. });
                            let field = h.events[i]
                                .action
                                .destination_field()
                                .map(|s| (s.token, s.spelling.clone()));
                            let w = d.results.entry(choice.into()).or_insert_with(|| Waiting {
                                target: *target,
                                field: field.clone(),
                                through,
                                occupied: 0,
                                assignments: BTreeMap::new(),
                            });
                            ensure!(
                                w.target == *target && w.through == through && w.field == field,
                                "different targets of one saved result"
                            );
                            if !through && field.is_none() {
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
                    } => to[*value] = Use::Discard(i),
                    _ => {}
                }
            }
            d.projections.push(names);
            d.consumers.push(to);
        }
        Ok(d)
    }

    // Placement can now see which ends intervene at the supplier.
    pub fn place(mut self, file: &File, f: &Function, t: &Table<'_>) -> Result<Self> {
        use Action::*;
        for (date, c) in t.columns.iter().enumerate() {
            match c.position.role {
                Operation::Load(_) | Operation::Borrow(_) | Operation::Read(_) => {
                    for (r, &l) in c.visits.iter() {
                        let Local::Event(k) = l else { unreachable!() };
                        let h = t.history(r);
                        let Use::Write(write, target) = self.consumers[r.0][k] else {
                            continue;
                        };
                        if t.subject_mark(r, k).is_some() {
                            continue;
                        }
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
                                    _ => self.objects[&date].keys().any(|p| p.root == target.slot),
                                };
                                if !same && !t.payments.ends.contains_key(&date) {
                                    continue;
                                }
                                Apart::Assignment
                            }
                            _ => continue,
                        };
                        ensure!(
                            *self.apart.entry(date).or_insert(separate) == separate,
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
                        if i != k
                            || target.token != f.bindings[target.slot].token
                            || t.omitted.contains(&target.slot)
                        {
                            return None;
                        }
                        let mut next = i;
                        for item in fields.iter().rev() {
                            match item.element {
                                Element::Produced(j) if j + 1 == next => next = j,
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
                        self.fresh.insert(date, slot);
                    }
                }
                _ => {}
            }
        }
        Ok(self)
    }
}
