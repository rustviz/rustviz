//! Endpoints of MIR operands. A route retains each input, including a
//! Move of scratch storage after a Copy or a Ref. The operation at the
//! original source belongs to the arrow, even over several assignments.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Input {
    pub at: Point,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Sink {
    Place(Slot),
    Value(Slot),
    Caller,
    Call(Point),
    /// A field or element of a value being constructed.
    Component { at: Point, of: Slot },
    /// An operator, test, or other use with no such destination.
    Read,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Route {
    /// Operands in execution order. The last consumes the last temporary.
    pub via: Vec<Input>,
    pub to: Sink,
}

#[derive(Default, Debug, Serialize)]
pub(crate) struct Uses {
    pub stores: Vec<Point>,
    pub inputs: Vec<Input>,
    pub drops: Vec<Point>,
    pub closes: Vec<Point>,
}

impl Uses {
    pub fn single(&self) -> bool { self.inputs.len()+self.drops.len() <= 1 }
}

#[derive(Debug, Serialize)]
pub(crate) struct Routes {
    pub uses: Vec<Uses>,
    pub paths: BTreeMap<Input,Route>,
    /// Where a freshly written value goes, including call results.
    pub result: Vec<Option<Sink>>,
    pub destination: Vec<Option<Point>>,
}

impl Table {
    pub fn operand(&self, input: Input) -> Use { self.steps[input.at].uses[input.index] }
    pub fn single(&self, s: Slot) -> bool {
        let v = &self.vars[s];
        v.temporary() && self.routes.uses[v.root()].single()
    }
}

struct Index<'a> {
    vars: &'a [Variable],
    steps: &'a [Step],
    uses: Vec<Uses>,
}

impl Index<'_> {
    fn consume(&self, via: &mut Vec<Input>, start: Input) -> Sink {
        let mut input = start;
        loop {
            let n = input.at;
            let step = &self.steps[n];
            via.push(input);
            if step.call.is_some() { return Sink::Call(n); }
            if step.form == Form::Return { return Sink::Caller; }
            let Some(dst) = step.dest() else { return Sink::Read };
            if step.form == Form::Aggregate {
                // A compound scratch value can be unpacked again at
                // once. Follow only the projection of this input field.
                let ordinal = step.uses[..input.index].iter()
                    .filter(|u| matches!(u.op,Operation::Move|Operation::Copy)).count();
                if let Some(part) = step.components.get(ordinal) {
                    if let Some(next) = self.field_use(dst,part) {
                        if !via.contains(&next) { input=next; continue; }
                    }
                }
                return Sink::Component { at:n, of:dst };
            }
            if !matches!(step.form, Form::Assign | Form::Raw) { return Sink::Read; }
            if dst == 0 { return Sink::Caller; }
            let Some(next) = self.through(dst) else {
                return self.stored(dst);
            };
            if via.contains(&next) { return Sink::Place(dst); }
            input = next;
        }
    }

    fn stored(&self,slot:Slot) -> Sink {
        let v=&self.vars[slot];
        if v.temporary() && self.uses[v.root()].single() {
            // A discarded value, or a value consumed by an operation
            // with no addressable destination. It has no second column.
            Sink::Value(slot)
        } else { Sink::Place(slot) }
    }
    fn through(&self, slot:Slot) -> Option<Input> { self.field_use(slot,&[]) }

    fn field_use(&self, slot: Slot, part:&[Part]) -> Option<Input> {
        let v = &self.vars[slot];
        if !v.temporary() || v.parent.is_some() { return None; }
        let uses = &self.uses[slot];
        if !uses.single() { return None; }
        let &input = uses.inputs.first()?;
        let op = self.steps[input.at].uses[input.index];
        let q = self.vars[op.slot].key.projection.strip_prefix(part)?;
        // A reborrow of the pointee of an unnamed reference retains the
        // first loan and both sites. A reference to the temporary itself
        // would be a different place.
        match (op.op,q) {
            (Operation::Copy|Operation::Move,[]) | (Operation::Borrow,[Part::Deref]) => Some(input),
            (Operation::Borrow,[]) if v.ty.reference.is_some() => Some(input),
            _ => None,
        }
    }
}

pub(super) fn analyze(vars: &[Variable], steps: &[Step], drops: &BTreeMap<Point,Destruction>) -> Routes {
    let mut uses: Vec<_> = (0..vars.len()).map(|_| Uses::default()).collect();
    for (n, step) in steps.iter().enumerate() {
        if step.check() { continue; }
        for (index, u) in step.uses.iter().enumerate() {
            let access = &mut uses[vars[u.slot].root()];
            match u.op {
                Operation::Store => access.stores.push(n),
                Operation::Close => access.closes.push(n),
                Operation::Drop => {
                    if drops.get(&n).is_some_and(|d| d.frequency != Frequency::Never) {
                        access.drops.push(n);
                    }
                }
                Operation::Move | Operation::Copy | Operation::Read | Operation::Borrow |
                Operation::Address | Operation::Inspect => access.inputs.push(Input { at:n,index }),
                Operation::Begin | Operation::Mention | Operation::Check => {}
            }
        }
    }
    let idx = Index { vars, steps, uses };
    let mut paths = BTreeMap::new();
    for u in &idx.uses {
        for &input in &u.inputs {
            let mut via = Vec::new();
            let to = idx.consume(&mut via,input);
            paths.insert(input,Route { via,to });
        }
    }
    let destination=steps.iter().enumerate().map(|(n,a)| {
        let dst=a.dest()?;
        Some(idx.through(dst).map_or(n,|i| paths[&i].via.last().unwrap().at))
    }).collect();
    let result = steps.iter().map(|a| {
        let dst = a.dest()?;
        if dst == 0 { return Some(Sink::Caller); }
        Some(idx.through(dst).map_or_else(||idx.stored(dst),|i| paths[&i].to))
    }).collect();
    Routes { uses:idx.uses, paths, result, destination }
}
