//! The ordinary marks at a written date before any contraction.
//! One port on a binding means one dot. On a call or a construction
//! it means the corresponding sign. A transfer joins its two ports
//! with a single arrow, coalescing the dots for a self-transfer.
use super::*;
use delivery::Use;
use history::{Cause, Input, Mode};
use position::Span;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Port {
    Binding(Slot),
    Saved(Span),
    Tested(Span),
    Temporary(Date),
    Function(Date),
    Build(Date),
    Caller,
    Literal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Shape {
    At(Port),
    Transfer { from: Port, to: Port, moved: bool },
}

impl Shape {
    fn flow(from: Port, to: Port, moved: bool) -> Self {
        Self::Transfer { from, to, moved }
    }
}

#[derive(Default)]
pub(super) struct Marks {
    pub ordinary: BTreeMap<Date, Shape>,
    pub charged_reads: BTreeSet<Date>,
    pub unused: Vec<BTreeMap<Id, super::super::Fact>>,
}

// A visible input already has a receiving sign, including
// when the value was copied through a pointer on just one arm.
fn input_arrow(h: &History, id: Id) -> bool {
    use Action::*;
    let source = &h.events[id].action;
    match source {
        Lend { value, .. } if h.private_temporary(*value) => false,
        Call { result, .. } => result.marked_result() || result.is_reference(),
        Read { .. } | Borrow { .. } | Lend { .. } | Build { .. } | Load { .. } => true,
        _ => source.reference_element().is_some(),
    }
}

impl Marks {
    // Prefer the last delivery into a call whose reference
    // result is discarded. Even a nested call can be its supplier.
    // A call with no such transfer still owes a sign of its own.
    fn signs(h: &History, uses: &[Use]) -> BTreeMap<Id, super::super::Fact> {
        use super::super::Fact;
        use Action::*;
        let discarded = |i| h.shared.results.contains_key(&i) && matches!(uses[i], Use::Unused);
        let mut signs = BTreeMap::new();
        for (id, dest) in uses.iter().enumerate() {
            let Use::Call(call) = *dest else { continue };
            if discarded(call) && input_arrow(h, id) {
                signs.insert(call, Fact::Event(id));
            }
        }
        for (id, end) in h.shared.ends.iter().enumerate() {
            if let Some(history::Holder::Argument { operand, call }) = end.last().map(|u| u.by) {
                if discarded(call) && end.issue != operand {
                    signs.entry(call).or_insert(Fact::Release(id));
                }
            }
        }
        // A selected argument already needs its sign on each
        // arm. A result discarded after the join gets its own.
        signs.retain(|&call, _| {
            let Call { args, .. } = &h.events[call].action else {
                return false;
            };
            !args.iter().any(|a| match *a {
                Input::From(k) => matches!(h.events[k].action, Save { .. }),
                _ => false,
            })
        });
        signs
    }

    pub fn collect(f: &Function, t: &Table<'_>) -> Result<Self> {
        let mut result = Self::default();
        result.unused = t
            .rows()
            .map(|(r, a)| Self::signs(a.history, &t.delivery.consumers[r.0]))
            .collect();
        for (r, _) in t.rows() {
            result.calculated_inputs(t, r)?;
        }
        for &(date, _) in t.payments.lost.keys() {
            if matches!(t.columns[date].position.role, Operation::Read(_)) {
                result.charged_reads.insert(date);
            }
        }
        for (at, c) in t.columns.iter().enumerate() {
            let mut common = None;
            for (row, &k) in c.visits.iter() {
                let mark = result.shape(f, t, at, row, k)?;
                ensure!(
                    *common.get_or_insert(mark) == mark,
                    "different ordinary marks at {:?}",
                    c.position
                );
            }
            if let Some(Some(mark)) = common {
                result.ordinary.insert(at, mark);
            }
        }
        Ok(result)
    }

    fn shape(
        &self,
        f: &Function,
        t: &Table<'_>,
        at: Date,
        row: Row,
        k: Local,
    ) -> Result<Option<Shape>> {
        use self::Port::{Binding, Caller, Function, Literal, Saved, Temporary, Tested};
        use Action::*;
        use Shape::At;
        let flow = Shape::flow;
        let h = t.history(row);
        let d = &t.delivery;
        let event = |i| t.date(row, Local::Event(i));
        let saved = |span| {
            let w = &d.results[&span];
            if w.alone() {
                Saved(span)
            } else {
                Binding(w.target.slot)
            }
        };
        let assembly = |date| {
            d.fresh
                .get(&date)
                .copied()
                .map_or(Port::Build(date), Binding)
        };
        let i = match k {
            Local::Event(i) => i,
            Local::Literal(i) => {
                let Write { target, .. } = h.events[i].action else {
                    unreachable!()
                };
                return Ok(Some(At(Binding(target.slot))));
            }
            Local::Element(i, n) => {
                let Action::Build { ref fields, .. } = h.events[i].action else {
                    unreachable!()
                };
                return Ok((!fields[n].written_constant()).then_some(At(assembly(event(i)?))));
            }
            Local::Close(_)
            | Local::Question(_)
            | Local::Split(_)
            | Local::Entrance(_)
            | Local::Join(_) => return Ok(None),
        };
        let e = &h.events[i];
        let usage = d.consumers[row.0][i];
        let silent = Ok(None);
        let dot = |s| Ok(Some(At(Binding(s))));
        let (from, moved) = match &e.action {
            Enter { slot } => {
                return Ok(Some(flow(
                    Caller,
                    Binding(*slot),
                    f.bindings[*slot].ty.moves(),
                )))
            }
            Empty { slot } => return dot(*slot),
            Complete { call } => {
                let Call { ref args, .. } = h.events[*call].action else {
                    bail!("missing call")
                };
                if let Some(Input::From(k)) = args.first() {
                    if let Lend { access, value, .. } = h.events[*k].action {
                        if access.kind == history::BorrowKind::Reserved
                            && !h.private_temporary(value)
                        {
                            return Ok(Some(flow(
                                Function(event(*call)?),
                                Temporary(event(*k)?),
                                false,
                            )));
                        }
                    }
                }
                return Ok(t
                    .payments
                    .starts
                    .contains(&at)
                    .then_some(At(Function(event(*call)?))));
            }
            Lend { value, .. } | EndTemporary { value, .. } if h.private_temporary(*value) => {
                return silent
            }
            Lend { .. } => (Temporary(at), false),
            EndTemporary { value, .. } => {
                let loan = d.temporary(row, *value)?;
                return Ok(Some(At(Temporary(event(loan)?))));
            }
            Mention { source, .. } => return dot(source.slot),
            Inspect { .. }
            | PrepareList { .. }
            | Retire { .. }
            | InspectResult { .. }
            | DropThrough { .. }
            | Unused { .. } => return silent,
            Read { source, mode, .. } => {
                if matches!(usage, Use::Calculation) && !self.charged_reads.contains(&at) {
                    return silent;
                }
                (Binding(source.slot), *mode == Mode::Move)
            }
            Load { source, .. } | Borrow { source, .. } => (Binding(source.slot), false),
            Call { result, .. } => {
                if d.delayed_unit(row, h, i) {
                    return silent;
                }
                match usage {
                    Use::Test(key) if result.needs_drop() => {
                        return Ok(Some(flow(Function(at), Tested(key), result.moves())))
                    }
                    Use::Call(_) | Use::Selected(_)
                        if !result.marked_result() && !result.is_reference() =>
                    {
                        return silent
                    }
                    Use::Unused if result.is_reference() => {
                        return Ok(
                            (!self.unused[row.0].contains_key(&i)).then_some(At(Function(at)))
                        )
                    }
                    Use::Test(_) | Use::Unused => {
                        return Ok(result.marked_result().then_some(At(Function(at))))
                    }
                    Use::Calculation => return silent,
                    Use::Caller if *result == crate::steps::Kind::UNIT => return silent,
                    _ => {}
                }
                (Function(at), h.moves(i, result))
            }
            Action::Build { result, .. } => {
                if let Some(&s) = d.fresh.get(&at) {
                    return dot(s);
                }
                (Port::Build(at), result.moves())
            }
            Compute { .. } => {
                return match usage {
                    Use::Build(j, _) => Ok(Some(At(assembly(event(j)?)))),
                    _ => silent,
                }
            }
            Save { choice, input, .. } => {
                if matches!(usage, Use::Calculation) {
                    return silent;
                }
                if let Use::Build(j, _) = usage {
                    return Ok(Some(At(assembly(event(j)?))));
                }
                if let Use::Call(j) = usage {
                    if let Input::From(k) = *input {
                        if input_arrow(h, k) {
                            return silent;
                        }
                    }
                    return Ok(Some(At(Function(event(j)?))));
                }
                return Ok((!matches!(input, Input::From(_))).then(|| At(saved((*choice).into()))));
            }
            Write { target, input, .. } | Store { target, input, .. } => {
                if let Input::From(k) = *input {
                    if let Save {
                        choice, ref result, ..
                    } = h.events[k].action
                    {
                        let from = saved(choice.into());
                        let to = Binding(target.slot);
                        return Ok(Some(if from == to {
                            At(to)
                        } else {
                            flow(from, to, result.moves())
                        }));
                    }
                    if d.delayed_unit(row, h, k) {
                        return Ok(Some(flow(Function(event(k)?), Binding(target.slot), false)));
                    }
                    if !d.apart.contains_key(&event(k)?) {
                        return silent;
                    }
                }
                if t.dates[row.0].contains_key(&Local::Literal(i)) {
                    return silent;
                }
                return dot(target.slot);
            }
            Drop {
                cause: Cause::Discard,
                ..
            } => return Ok(Some(At(Temporary(at)))),
            Drop {
                cause: Cause::Test { turn, .. },
                ..
            } => return Ok(Some(At(Tested(h.turns[*turn].fork.extent.into())))),
            Drop {
                cause: Cause::Exit(_) | Cause::Replace(_),
                ..
            } => bail!("destruction outside its payment"),
            Return { input } => {
                return Ok((!matches!(input, Input::From(_))).then_some(flow(
                    Literal,
                    Caller,
                    f.result.moves(),
                )))
            }
        };
        let dest = match usage {
            Use::Write(_, _) if d.apart.contains_key(&at) => return Ok(Some(At(from))),
            Use::Write(_, target) => Binding(target.slot),
            Use::Build(j, _) => assembly(event(j)?),
            Use::Call(j) | Use::Selected(j) => Function(event(j)?),
            Use::Save(span) => saved(span),
            Use::Temporary(j) => Temporary(event(j)?),
            Use::Caller => Caller,
            Use::Test(_) | Use::Calculation | Use::Unused => return Ok(Some(At(from))),
        };
        Ok(Some(flow(from, dest, moved)))
    }
}
