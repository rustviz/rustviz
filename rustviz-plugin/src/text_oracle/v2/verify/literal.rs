//! A literal can own a value between construction and destructuring
//! even when there is no binding for the whole tuple or struct.
use super::*;
use rustc_hir::{
    intravisit::{self, Visitor},
    Expr, ExprKind,
};
use rustc_middle::ty::TypeVisitableExt;

struct Written {
    span: rustc_span::Span,
    shape: Shape,
    arity: usize,
    count: usize,
}

#[derive(PartialEq)]
enum Shape {
    Tuple,
    Array,
    Struct,
}

#[derive(PartialEq)]
pub(in super::super) enum Direction {
    Into,
    OutOf,
}

impl<'h> Visitor<'h> for Written {
    fn visit_expr(&mut self, e: &'h Expr<'h>) {
        if !e.span.from_expansion() && self.span.source_equal(e.span) {
            let matched = match e.kind {
                ExprKind::Tup(xs) => self.shape == Shape::Tuple && self.arity == xs.len(),
                ExprKind::Array(xs) => self.shape == Shape::Array && self.arity == xs.len(),
                ExprKind::Struct(_, fields, _) => {
                    self.shape == Shape::Struct && self.arity == fields.len()
                }
                _ => false,
            };
            self.count += usize::from(matched);
        }
        intravisit::walk_expr(self, e);
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A call result can itself be an input (without a field
    // projection). The source dot owes the whole-move consequence.
    pub(super) fn literal_argument(
        &self,
        at: Location,
        source: &PlaceId,
        md: &MoveData<'tcx>,
    ) -> Option<Fact> {
        if !source.projection.is_empty() {
            return None;
        }
        let local = source.local;
        let &[call] = self.definitions.get(&local)?.as_slice() else {
            return None;
        };
        let (result, _, _) = self.temporary_result(call, local)?;
        let ty = self.mir.local_decls[local].ty;
        if result.ty != Category::Value
            || ty.has_param()
            || !ty.needs_drop(self.tcx, self.mir.typing_env(self.tcx))
            || self.consumer(call, Place::from(local))? != at
        {
            return None;
        }
        let (dest, Rvalue::Aggregate(kind, ops)) = self.assignment(at)? else {
            return None;
        };
        let mut receiver = self.literal_product(at, *dest)?;
        let i = ops
            .iter()
            .position(|op| matches!(op,Operand::Move(q) if q.as_local()==Some(local)))?;
        if !md.loc_map[at]
            .iter()
            .any(|&k| md.move_paths[md.moves[k].path].place.as_local() == Some(local))
        {
            return None;
        }
        let component = self.component(kind, i, ops.len())?;
        component.project(&mut receiver.id, &mut receiver.name);
        receiver.components.push(component);
        Some(Fact::Consumed {
            source: result,
            recipient: Some(receiver),
            resource: true,
            mutable: false,
            replaced: false,
            macro_name: None,
            expansion_input: None,
        })
    }

    pub(super) fn literal_direction(&self, fact: &Fact, route: &[Location]) -> Option<Direction> {
        let (Fact::Move {
            source,
            to: Destination::Place(dest),
            ..
        }
        | Fact::Copy {
            source,
            to: Destination::Place(dest),
            ..
        }) = fact
        else {
            return None;
        };
        if !dest.components.is_empty()
            && self
                .literal_product(*route.last()?, Place::from(dest.id.local))
                .is_some()
        {
            return Some(Direction::Into);
        }
        if source.id.projection.is_empty() || self.names.contains_key(&source.id.local) {
            return None;
        }
        let &[def] = self.definitions.get(&source.id.local)?.as_slice() else {
            return None;
        };
        self.literal_product(def, Place::from(source.id.local))?;
        Some(Direction::OutOf)
    }

    // Replay the claimed chain from its actual MIR operands. Neither
    // the endpoint's label nor the order of temporary columns is
    // evidence. Staging a Copy into a slot can precede a MIR Move.
    pub(super) fn check_literal_route(&self, p: &Proven, md: &MoveData<'tcx>) -> Option<()> {
        let direction = p.execution.literal.as_ref()?;
        let (Fact::Move {
            source,
            to: Destination::Place(dest),
            operand,
        }
        | Fact::Copy {
            source,
            to: Destination::Place(dest),
            operand,
        }) = &p.fact
        else {
            return None;
        };
        let &[head, ref tail @ ..] = p.route.as_slice() else {
            return None;
        };
        if p.domain.witness != MarkWitness::Point(Cut::At(head)) {
            return None;
        }
        let (write, rv) = self.assignment(head)?;
        let first = match rv {
            Rvalue::Use(op) if *operand == 0 => op,
            Rvalue::Aggregate(_, ops) => ops.iter().nth(*operand)?,
            _ => return None,
        };
        let value = first.place()?;
        if PlaceId::new(self.tcx, value) != source.id {
            return None;
        }
        if matches!(p.fact, Fact::Move { .. }) {
            if !matches!(first, Operand::Move(_))
                || !md.loc_map[head]
                    .iter()
                    .any(|&k| md.move_paths[md.moves[k].path].place == value)
            {
                return None;
            }
        } else if !matches!(first, Operand::Copy(_)) {
            return None;
        }
        if *direction == Direction::OutOf {
            let &[def] = self.definitions.get(&value.local)?.as_slice() else {
                return None;
            };
            if !tail.is_empty()
                || !matches!(rv, Rvalue::Use(_))
                || self.receiving_place(*write)? != *dest
                || self.prior(value, head)? != def
                || self.name_projection(
                    value,
                    0,
                    self.literal_product(def, Place::from(value.local))?.name,
                )? != *source
            {
                return None;
            }
            return Some(());
        }
        let mut pieces = vec![];
        if let Rvalue::Aggregate(kind, ops) = rv {
            pieces.push(self.component(kind, *operand, ops.len())?);
        }
        let mut last = head;
        let mut slot = *write;
        for &step in tail {
            let local = slot.as_local()?;
            if self.definitions.get(&local)?.as_slice() != [last] || self.straight(last, step)? == 0
            {
                return None;
            }
            let (dst, rvalue) = self.assignment(step)?;
            match rvalue {
                Rvalue::Use(op) if op.place() == Some(slot) => {}
                Rvalue::Aggregate(kind, ops) => {
                    let mut used = ops
                        .iter()
                        .enumerate()
                        .filter(|(_, o)| o.place() == Some(slot));
                    let (i, _) = used.next()?;
                    if used.next().is_some() {
                        return None;
                    }
                    pieces.push(self.component(kind, i, ops.len())?);
                }
                _ => return None,
            }
            last = step;
            slot = *dst;
        }
        let mut owner = self.literal_product(last, slot)?;
        pieces.reverse();
        if pieces.is_empty() || pieces != dest.components {
            return None;
        }
        for field in pieces {
            field.project(&mut owner.id, &mut owner.name);
        }
        (owner.id == dest.id && owner.name == dest.name && source.ty == dest.ty).then_some(())
    }

    // Only use a source-level literal. Internal argument packs and
    // compiler-generated state tuples are not student destinations.
    pub(super) fn literal_product(&self, at: Location, root: Place<'tcx>) -> Option<Named> {
        let l = root.as_local()?;
        if l.index() <= self.mir.arg_count
            || self.mir.local_decls[l].is_user_variable()
            || self.raw.mir.names.contains_key(&l.as_u32())
            || self.definitions.get(&l)?.as_slice() != [at]
            || !self.mir.local_decls[l]
                .ty
                .needs_drop(self.tcx, self.mir.typing_env(self.tcx))
        {
            return None;
        }
        let (p, Rvalue::Aggregate(kind, args)) = self.assignment(at)? else {
            return None;
        };
        let span = self.mir.source_info(at).span;
        if *p != root || span.is_dummy() || span.from_expansion() || args.is_empty() {
            return None;
        }
        let (shape, name) = match kind.as_ref() {
            AggregateKind::Tuple => (Shape::Tuple, "a temporary tuple"),
            AggregateKind::Array(_) => (Shape::Array, "a temporary array"),
            AggregateKind::Adt(id, _, _, _, None) if self.tcx.adt_def(*id).is_struct() => {
                (Shape::Struct, "a temporary value")
            }
            _ => return None,
        };
        let mut written = Written {
            span,
            shape,
            arity: args.len(),
            count: 0,
        };
        written.visit_body(
            self.tcx
                .hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?,
        );
        (written.count == 1).then(|| Named {
            id: PlaceId::local(l),
            ty: Category::Value,
            components: vec![],
            name: name.into(),
        })
    }

    // The projection and variant are those of the actual MIR operand.
    // Require the very same reaching aggregate that received the input.
    pub(super) fn literal_member(
        &self,
        at: Location,
        from: &Target,
        p: Place<'tcx>,
    ) -> Option<Named> {
        if p.projection.is_empty() || p.is_indirect() || !self.place_matches(from, p) {
            return None;
        }
        let def = self.prior(p, at)?;
        self.literal_product(def, Place::from(p.local))?;
        self.anonymous_storage(at, p)
    }
}
