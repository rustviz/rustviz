//! Give each assembly either a fresh column or a numbered sign.
//! An arrow dates the transfer of one saved input. It never looks
//! up that input at the later instant when the product is complete.
use super::*;
use crate::steps::{
    history::{Constructor, Contribution, Element, Initialization, Literal, Shape},
    words::{Assembly, Delivery, Product, Repetition, Supply},
};

#[derive(Clone, Copy)]
pub(in crate::steps::page) enum Mount {
    Fresh(Id, Place),
    Number(usize),
}

// A column can stand for an uninterrupted fresh construction only
// if that is a complete account on *every* visit to this expression.
fn fresh(
    f: &Function,
    h: &History,
    i: Id,
    site: Site,
    fields: &[history::Contribution],
) -> Option<Mount> {
    let write = i + 1;
    let Write {
        target,
        input: Input::From(k),
    } = h.events.get(write)?.action
    else {
        return None;
    };
    if k != i || target.token != f.bindings[target.slot].token {
        return None;
    }
    let mut next = i;
    let together = fields.iter().rev().all(|item| match item.element {
        Element::Produced(k) if k + 1 == next => {
            next = k;
            true
        }
        Element::Constant { cut, .. } => cut == next,
        _ => false,
    });
    (together
        && !h
            .closes
            .iter()
            .any(|c| site.start <= c.block.start && c.block.end <= site.end)
        && !h.gaps.iter().any(|g| next < g.cut && g.cut <= write)
        && !h.shared.ends.iter().any(|end| {
            let at = end.at(&h.turns);
            (next, usize::MAX) <= at && at < (i, usize::MAX)
        }))
    .then_some(Mount::Fresh(write, target))
}

pub(in crate::steps::page) fn mounts(
    f: &Function,
    paths: &crate::steps::paths::Paths<History>,
) -> Vec<BTreeMap<Id, Mount>> {
    let mut out = Vec::new();
    let mut heads = BTreeMap::new();
    for path in paths.iter() {
        let h = &path.value;
        let mut visit = BTreeMap::new();
        for (i, e) in h.events.iter().enumerate() {
            let Build {
                site,
                shape,
                fields,
                ..
            } = &e.action
            else {
                continue;
            };
            let occurrences = heads.entry(shape.head.start).or_insert_with(Vec::new);
            occurrences.push((out.len(), i));
            if let Some(m) = fresh(f, h, i, *site, fields) {
                visit.insert(i, m);
            }
        }
        out.push(visit);
    }
    let mut n = 0;
    for word in heads.into_values() {
        if word.iter().any(|(v, id)| !out[*v].contains_key(id)) {
            n += 1;
            for (v, id) in word {
                out[v].insert(id, Mount::Number(n));
            }
        }
    }
    out
}

// A constant at the end of a field follows any block it completes,
// and precedes later closes at the very same event cut.
pub(super) fn constants(h: &History) -> Vec<(usize, usize, Id, usize)> {
    let mut out = vec![];
    for (id, e) in h.events.iter().enumerate() {
        if let Build { fields, .. } = &e.action {
            for (n, part) in fields.iter().enumerate() {
                if part.written_constant() {
                    continue;
                }
                if let Element::Constant { cut, .. } = part.element {
                    out.push((cut, part.field.expression.end, id, n));
                }
            }
        }
    }
    out.sort_unstable();
    out
}

fn product(book: &Book<'_>, id: Id, shape: &Shape, ty: &Kind, fields: &[Contribution]) -> Product {
    match &shape.constructor {
        Constructor::Variant { name, .. } => Product::Variant(ty.clone(), name.clone()),
        Constructor::EmptyVector => Product::EmptyVector(ty.clone()),
        Constructor::List => Product::List(ty.clone(), fields.len()),
        Constructor::Repeat {
            element,
            initialization,
        } => {
            let length = match &fields[1].element {
                Element::Constant { value, .. } => match &value.value {
                    Literal::Scalar { bits, .. } => {
                        Some(u128::from_str_radix(bits, 16).expect("typed length"))
                    }
                    _ => unreachable!("usize length"),
                },
                Element::Produced(_) => None,
            };
            // With no intervening evaluation the old name unambiguously
            // identifies the supplied value. Otherwise refer to the input.
            let source = match fields[0].element {
                Element::Produced(k) if k + 1 == id && !element.is_reference() => {
                    match book.h.events[k].action {
                        Read {
                            source,
                            mode: Mode::Move | Mode::Copy,
                            ..
                        } => Some(book.f.bindings[source.slot].label.clone()),
                        _ => None,
                    }
                }
                _ => None,
            };
            let method = match (initialization, &fields[0].element) {
                (Initialization::TestZero, Element::Constant { value, .. }) => match &value.value {
                    Literal::Scalar { bits, .. } if bits == "0" => Initialization::Fill,
                    Literal::Scalar { .. } => Initialization::Clone,
                    _ => *initialization,
                },
                _ => *initialization,
            };
            let effect = match length {
                Some(0) if element.needs_drop() => Repetition::Dropped,
                Some(0) => Repetition::Evaluated,
                Some(1) => Repetition::Kept,
                None if method == Initialization::TestZero && element.needs_drop() => {
                    Repetition::DropIfEmpty
                }
                _ if method != Initialization::Clone => Repetition::LengthOnly,
                Some(n) => Repetition::Clones {
                    count: n - 1,
                    source,
                },
                None => Repetition::CloneForLength,
            };
            Product::Repeat {
                effect,
                vector: ty.clone(),
                element: element.clone(),
                length,
            }
        }
        Constructor::Tuple | Constructor::Struct => Product::Plain(ty.clone()),
    }
}

impl Book<'_> {
    // Keep the resolved identity on the outgoing sign. The arrow
    // can then name just the transfer, even for a nested result.
    pub(super) fn build_sign(&self, port: Port, word: Word) -> Sign {
        let Port::Build(id, n) = port else {
            unreachable!()
        };
        let mut words = vec![word];
        if words[0].fact == Fact::Event(id) {
            let Build {
                shape,
                fields,
                result,
                ..
            } = &self.h.events[id].action
            else {
                unreachable!()
            };
            words.push(Word::new(
                Fact::ResultType(id),
                Claim::ResultType(n, product(self, id, shape, result, fields)),
                shape.head,
            ));
        }
        Sign { port, words }
    }

    fn diamond(&mut self, row: usize, port: Port, word: Word) {
        let mut m = Moment::dots(row, vec![]);
        m.signs.push(self.build_sign(port, word));
        self.body.moments.push(m);
    }

    pub(super) fn contribute(&mut self, id: Id, n: usize) {
        let Build {
            shape,
            fields,
            result,
            ..
        } = &self.h.events[id].action
        else {
            unreachable!()
        };
        let part = &fields[n];
        let field = &part.field;
        let position = if matches!(shape.constructor, Constructor::Repeat { .. }) {
            if field.index == 0 {
                "value to repeat".into()
            } else {
                "length".into()
            }
        } else if matches!(shape.constructor, Constructor::Tuple | Constructor::List) {
            format!("element {}", field.index)
        } else if let Some(name) = &field.name {
            format!("field {name}")
        } else {
            format!("field {}", field.index)
        };
        let (assembly, recipient, target) = match self.builds[&id] {
            Mount::Fresh(_, p) => (
                Assembly::Binding(self.f.bindings[p.slot].label.clone()),
                Port::Column(p.slot),
                Some(p.token),
            ),
            Mount::Number(n) => (Assembly::Number(n), Port::Build(id, n), None),
        };
        let (row, fact, origin, from, source, moved) = match &part.element {
            Element::Constant { value, row, .. } => {
                let supply = match value.value {
                    Literal::Scalar { .. } | Literal::Text(_) => Supply::Block,
                    _ => Supply::Unit,
                };
                (*row, Fact::Element(id, n), value.site, supply, None, false)
            }
            Element::Produced(k) => {
                let e = &self.h.events[*k];
                let (origin, from, source, moved) = match &e.action {
                    Borrow { source, access, .. } => (
                        source.token,
                        Supply::Address {
                            owner: self.f.bindings[source.slot].label.clone(),
                            access: *access,
                            weakened: self.h.shared.weakens(*k),
                        },
                        Some(Port::Column(source.slot)),
                        false,
                    ),
                    Load { source, .. } => (
                        source.token,
                        Supply::Through(self.pointed(*k, source.slot)),
                        Some(Port::Column(source.slot)),
                        false,
                    ),
                    Read { source, mode, .. } => {
                        let name = self.f.bindings[source.slot].label.clone();
                        let moved = *mode == Mode::Move;
                        let supply = if moved {
                            Supply::Move(name)
                        } else {
                            Supply::Copy(name)
                        };
                        (source.token, supply, Some(Port::Column(source.slot)), moved)
                    }
                    Call { path, result, .. } => (
                        *path,
                        if result.is_reference() {
                            Supply::Reference {
                                call: self.body.calls[k].0.clone(),
                                mutable: result.is_mutable_reference(),
                                slice: self.h.shared.slices.contains(k),
                                owners: result_owners(self.f, self.h, *k),
                            }
                        } else {
                            Supply::Call(self.body.calls[k].0.clone(), result.clone())
                        },
                        Some(Port::Function(*k)),
                        result.moves(),
                    ),
                    Compute { site, .. } => (*site, Supply::Calculation, None, false),
                    Build { shape, result, .. } => {
                        let Mount::Number(n) = self.builds[k] else {
                            unreachable!()
                        };
                        (
                            shape.head,
                            Supply::Built(n, result.clone()),
                            Some(Port::Build(*k, n)),
                            result.moves(),
                        )
                    }
                    _ => unreachable!("a whole field producer"),
                };
                (e.row, Fact::Event(*k), origin, from, source, moved)
            }
        };
        let claim = Claim::Contribute {
            from,
            position,
            product: product(self, id, shape, result, fields),
            assembly,
        };
        let mut word = Word::new(fact, claim, origin);
        if let Fact::Event(k) = fact {
            if let Call { ref requires, .. } = self.h.events[k].action {
                for input in requires {
                    word = word.also(input.site);
                }
            }
        }
        if let Some(label) = field.label {
            word = word.also(label)
        }
        word = word.also(shape.head);
        if let Some(binding) = target {
            word = word.also(binding)
        }
        let mut dots = vec![];
        if let Some(Port::Column(s)) = source {
            let Fact::Event(k) = fact else { unreachable!() };
            let brush = if moved {
                Brush::Missing
            } else {
                self.access(s, (k, None))
            };
            if matches!(self.h.events[k].action, Load { .. }) {
                word = self.link_owner(k, word);
                dots.push(self.starred(k, s, word.clone()));
            } else {
                dots.push(self.named(s, word.clone(), brush));
            }
        }
        if let Port::Column(s) = recipient {
            // The name starts with no whole value. Only the final
            // receipt below can turn on its full stroke.
            dots.push(self.named(s, word.clone(), Brush::Missing));
        }
        match source {
            Some(from) => self.transfer(row, from, recipient, moved, word, dots),
            None if dots.is_empty() => self.diamond(row, recipient, word),
            None => self.body.moments.push(Moment::dots(row, dots)),
        }
    }

    pub(super) fn finish_build(&mut self, id: Id) {
        let e = &self.h.events[id];
        let Build {
            shape,
            fields,
            result,
            ..
        } = &e.action
        else {
            unreachable!()
        };
        let row = e.row;
        let n = match self.builds[&id] {
            Mount::Fresh(write, p) => {
                let claim = Claim::Fresh(
                    self.f.bindings[p.slot].label.clone(),
                    product(self, id, shape, result, fields),
                );
                let word = Word::new(Fact::Event(id), claim, shape.head).also(p.token);
                let mut dot = self.receipt(write, p, word);
                if fields.iter().any(|f| !f.written_constant()) {
                    let m = self.body.moments.last_mut().unwrap();
                    if m.row == row {
                        let final_input = m.dots.iter_mut().find(|d| d.slot == p.slot).unwrap();
                        final_input.words.append(&mut dot.words);
                        final_input.install = dot.install;
                        final_input.after = dot.after;
                        return;
                    }
                }
                self.body.moments.push(Moment::dots(row, vec![dot]));
                return;
            }
            Mount::Number(n) => n,
        };
        let from = Port::Build(id, n);
        let named = |s: Slot| self.body.columns[s].label.clone();
        let to = match self.to[id] {
            Destination::Store(write, p) if matches!(self.h.events[write].action, Store { .. }) => {
                Delivery::Through(self.pointed(write, p.slot))
            }
            Destination::Store(write, p) => match self.replaced(write) {
                Some(_) if self.h.turns.is_empty() => Delivery::Replace(named(p.slot)),
                _ => Delivery::Named(named(p.slot)),
            },
            Destination::Saving(r) => {
                Delivery::Named(format!("the result of the {} expression", r.keyword))
            }
            Destination::ChosenArgument(i) | Destination::Argument(i) => {
                Delivery::Call(self.body.calls[&i].0.clone())
            }
            Destination::Temporary { slot, .. } => Delivery::Named(named(slot)),
            Destination::Caller => Delivery::Caller,
            Destination::Unused => Delivery::Unused,
            _ => unreachable!("nested construction is already an input"),
        };
        let claim = Claim::Finish {
            number: n,
            ty: result.clone(),
            to,
        };
        let mut word = Word::new(Fact::Event(id), claim, shape.head);
        if let Destination::Unused = self.to[id] {
            self.diamond(row, from, word);
            return;
        }
        let (dest, _, token) = self.destination(self.to[id]);
        if let Some(site) = token {
            word = word.also(site)
        }
        let dots = match self.to[id] {
            Destination::Store(write, p) => {
                if matches!(self.h.events[write].action, Store { .. }) {
                    word = self.link_owner(write, word)
                }
                vec![self.receipt(write, p, word.clone())]
            }
            Destination::Saving(r) => vec![self.named(r.slot, word.clone(), Brush::Waiting)],
            Destination::Temporary { slot, .. } => {
                vec![self.named(slot, word.clone(), Brush::Double)]
            }
            _ => vec![],
        };
        self.transfer(row, from, dest, result.moves(), word, dots);
    }
}
