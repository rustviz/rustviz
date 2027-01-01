//! Give each assembly either a fresh column or a numbered sign.
//! An arrow dates the transfer of one saved input. It never looks
//! up that input at the later instant when the product is complete.
use super::*;
use crate::steps::{
    history::{Constructor, Element, Literal, Shape},
    words::{Assembly, Delivery, Product, Supply},
};

#[derive(Clone, Copy)]
pub(super) enum Mount {
    Fresh(Id, Place),
    Number(usize),
}

pub(super) fn mounts(f: &Function, h: &History, to: &[Destination]) -> BTreeMap<Id, Mount> {
    let mut numbered = vec![];
    let mut out = BTreeMap::new();
    for (i, event) in h.events.iter().enumerate() {
        let Build {
            site,
            shape,
            fields,
            ..
        } = &event.action
        else {
            continue;
        };
        // Work backwards over the uninterrupted deliveries. No
        // intervening instruction, block (even empty) or edit.
        if let Destination::Store(write, p) = to[i] {
            let mut next = i;
            let together = fields.iter().rev().all(|item| match item.element {
                Element::Produced(k) if k + 1 == next => {
                    next = k;
                    true
                }
                Element::Constant { cut, .. } => cut == next,
                _ => false,
            });
            if together
                && write == i + 1
                && p.token == f.bindings[p.slot].token
                && !h
                    .closes
                    .iter()
                    .any(|c| site.start <= c.block.start && c.block.end <= site.end)
                && !h.gaps.iter().any(|g| next < g.cut && g.cut <= write)
                && !h
                    .shared
                    .ends
                    .iter()
                    .any(|end| next <= end.after && end.after < i)
            {
                out.insert(i, Mount::Fresh(write, p));
                continue;
            }
        }
        numbered.push((shape.head.start, i));
    }
    numbered.sort_unstable();
    for (n, (_, i)) in numbered.into_iter().enumerate() {
        out.insert(i, Mount::Number(n + 1));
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

fn product(shape: &Shape, ty: &Kind) -> Product {
    match &shape.constructor {
        Constructor::Variant { name, .. } => Product::Variant(ty.clone(), name.clone()),
        Constructor::EmptyVector => Product::EmptyVector(ty.clone()),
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
            let Build { shape, result, .. } = &self.h.events[id].action else {
                unreachable!()
            };
            words.push(Word::new(
                Fact::ResultType(id),
                Claim::ResultType(n, product(shape, result)),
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
        let position = if shape.constructor == Constructor::Tuple {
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
                    Literal::Scalar { .. } => Supply::Block,
                    _ => Supply::Unit,
                };
                (*row, Fact::Element(id, n), value.site, supply, None, false)
            }
            Element::Produced(k) => {
                let e = &self.h.events[*k];
                let (origin, from, source, moved) = match &e.action {
                    Load { source, field, .. } => (
                        source.token,
                        Supply::Through(self.pointed(*k)),
                        Some(Port::Column(
                            self.body.groups.column(source.subject(field.as_ref())),
                        )),
                        false,
                    ),
                    Read {
                        source,
                        mode,
                        field,
                        ..
                    } => {
                        let col = self.body.groups.column(source.subject(field.as_ref()));
                        let name = self.operand_name(*k, col);
                        let moved = *mode == Mode::Move;
                        let supply = if moved {
                            Supply::Move(name)
                        } else {
                            Supply::Copy(name)
                        };
                        (source.token, supply, Some(Port::Column(col)), moved)
                    }
                    Call { path, result, .. } => (
                        *path,
                        Supply::Call(self.body.calls[k].0.clone(), result.clone()),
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
            product: product(shape, result),
            assembly,
        };
        let mut word = Word::new(fact, claim, origin);
        if let Fact::Event(k) = fact {
            word = self.link_field(k, word);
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
                    product(shape, result),
                );
                let word = Word::new(Fact::Event(id), claim, shape.head).also(p.token);
                let mut dot = self.receipt(write, p, word);
                if fields.iter().any(|f| !f.written_constant()) {
                    let m = self.body.moments.last_mut().unwrap();
                    if m.row == row {
                        let final_input = m.dots.iter_mut().find(|d| d.slot == p.slot).unwrap();
                        final_input.words.append(&mut dot.words);
                        final_input.installs = true;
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
            Destination::Store(write, _) if matches!(self.h.events[write].action, Store { .. }) => {
                Delivery::Through(self.pointed(write))
            }
            Destination::Store(write, p) => match self.replaced(write) {
                Some(drop) => match self.old_fields(p.slot, drop) {
                    Some(fields) => {
                        Delivery::ReplaceParts(self.operand_name(write, p.slot), fields)
                    }
                    None => Delivery::Replace(self.operand_name(write, p.slot)),
                },
                None => Delivery::Named(self.operand_name(write, p.slot)),
            },
            Destination::Argument(i) => Delivery::Call(self.body.calls[&i].0.clone()),
            Destination::Temporary(s) => Delivery::Named(named(s)),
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
                word = self.link_field(write, word);
                if matches!(self.h.events[write].action, Store { .. }) {
                    word = self.link_owner(write, word)
                }
                vec![self.receipt(write, p, word.clone())]
            }
            Destination::Temporary(s) => vec![self.named(s, word.clone(), Brush::Double)],
            _ => vec![],
        };
        self.transfer(row, from, dest, result.moves(), word, dots);
    }
}
