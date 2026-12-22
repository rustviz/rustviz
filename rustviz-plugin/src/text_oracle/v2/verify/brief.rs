//! Conditions that must survive shortening a tooltip. These refine the
//! wording of an existing proof without changing the event or its target.
use super::*;

pub(super) fn conditions<'tcx>(c: &Compiler<'_, 'tcx>, md: &MoveData<'tcx>, proofs: &mut [Proven]) {
    // Keep a whole-value gap distinct from a possible partial move.
    // Only use the shorter "uninitialized" form when every recorded
    // initialization and move of this local affects the whole value.
    let partial: BTreeSet<Local> = md
        .moves
        .iter()
        .map(|m| m.path)
        .chain(md.inits.iter().map(|i| i.path))
        .filter_map(|path| {
            let place = md.move_paths[path].place;
            (!place.projection.is_empty()).then_some(place.local)
        })
        .collect();
    for p in proofs {
        match &p.fact {
            Fact::Access { place, access, .. }
                if matches!(
                    access,
                    Access::SharedLoan | Access::Constraint { mutable: false, .. }
                ) || p.execution.shared_target.is_some() =>
            {
                let id = match access {
                    Access::Constraint {
                        target,
                        through: false,
                        ..
                    } if place.id.contains(&target.id) => &target.id,
                    _ => &place.id,
                };
                p.execution.brief_read_only = read_only(c, id);
            }
            Fact::Join {
                place, moved: None, ..
            } => {
                p.execution.brief_whole_only =
                    place.id.projection.is_empty() && !partial.contains(&place.id.local);
            }
            Fact::Drop {
                place,
                decision:
                    DropDecision::Runtime {
                        how: Lowering::Discriminant,
                        retained,
                        cleanup: None,
                        ..
                    },
                temporary: false,
                ..
            } if retained == &place.id => {
                let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                    continue;
                };
                if let Some(moves) = emptied(c, md, &place.id, at) {
                    p.execution.brief_empty_variant = true;
                    p.evidence.push_str(&format!(
                        " | whole enum or only field needing drop moved on every entry: {moves:?}"
                    ));
                }
            }
            _ => {}
        }
    }
}

// Freeze alone doesn't cover a Cell behind a pointer. Walk *all* type
// arguments, including those of nested containers and references. For
// an opaque type or a struct with hidden fields, keep the explicit
// restrictions instead of making a claim about its contents.
fn read_only(c: &Compiler<'_, '_>, id: &PlaceId) -> bool {
    use rustc_span::sym;
    let Some(place) = state::State::product_place(c, id) else {
        return false;
    };
    // Borrowck MIR can still contain region variables. Trait queries
    // may hash their input, so erase those regions first.
    let ty = c.tcx.erase_and_anonymize_regions(place.ty(c.mir, c.tcx).ty);
    crate::facts::type_parts::is_freeze(c.tcx, c.mir, ty)
        && ty
            .walk()
            .filter_map(|arg| arg.as_type())
            .all(|part| match part.kind() {
                ty::Bool
                | ty::Char
                | ty::Int(_)
                | ty::Uint(_)
                | ty::Float(_)
                | ty::Str
                | ty::Tuple(_)
                | ty::Array(..)
                | ty::Slice(_)
                | ty::Ref(..) => true,
                ty::Adt(def, _) => {
                    def.is_box()
                        || c.tcx.is_lang_item(def.did(), rustc_hir::LangItem::String)
                        || [sym::Vec, sym::Option, sym::Result]
                            .iter()
                            .any(|&name| c.tcx.is_diagnostic_item(name, def.did()))
                        || def.is_struct() && def.non_enum_variant().fields.is_empty()
                }
                _ => false,
            })
}

// A retained variant switch can itself be behind a whole-value flag.
// Walk normal predecessors of this precise drop. Stop each route at
// the first touch of the enum. It must move out either the entire
// enum or its variant's only field needing drop. A write, another use
// or even one unaccounted entry invalidates the empty-drop explanation.
fn emptied<'tcx>(
    c: &Compiler<'_, 'tcx>,
    md: &MoveData<'tcx>,
    id: &PlaceId,
    at: Location,
) -> Option<BTreeMap<Location, Place<'tcx>>> {
    let TerminatorKind::Drop {
        place,
        replace: false,
        ..
    } = *c.term(at)?
    else {
        return None;
    };
    let local = id.local;
    if place.as_local() != Some(local)
        || c.mir[at.block].is_cleanup
        || !c.reachable.contains(&at)
        || c.exposed.contains(&local)
    {
        return None;
    }
    // A Box keeps its allocation even when the enum it owns is empty.
    // product_place accepts a dereference here only for an owned Box.
    // Require every move to start at the exact retained enum place.
    let value = state::State::product_place(c, id)?;
    if !matches!(value.projection[..], [] | [ProjectionElem::Deref]) {
        return None;
    }
    let ty::Adt(adt, args) = *value.ty(c.mir, c.tcx).ty.kind() else {
        return None;
    };
    if !adt.is_enum() || adt.has_dtor(c.tcx) {
        return None;
    }
    let touches = c.uses.touches.get(&local)?;
    let mut moves = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut todo = vec![at];
    while let Some(to) = todo.pop() {
        if !seen.insert(to) {
            continue;
        }
        if to == Location::START {
            return None;
        }
        let mut incoming = c
            .prev
            .get(&to)?
            .iter()
            .filter(|&&from| c.real_edge(from, to))
            .peekable();
        incoming.peek()?;
        for &from in incoming {
            if !touches.contains(&from) {
                todo.push(from);
                continue;
            }
            let (dest, Rvalue::Use(Operand::Move(src))) = c.assignment(from)? else {
                return None;
            };
            if dest.local == local
                || src.local != local
                || !md.loc_map[from]
                    .iter()
                    .any(|&i| md.move_paths[md.moves[i].path].place == *src)
            {
                return None;
            }
            match src.projection[..].strip_prefix(&value.projection[..])? {
                [] => {}
                [
                    ProjectionElem::Downcast(_, v),
                    ProjectionElem::Field(taken, _),
                ] => {
                    // A sibling String still needs dropping. A sibling
                    // u8 can remain initialized without a destructor.
                    let fields = &adt.variant(*v).fields;
                    let env = c.mir.typing_env(c.tcx);
                    if fields.iter_enumerated().any(|(index, f)| {
                        index != *taken
                            && c.tcx
                                .erase_and_anonymize_regions(crate::facts::type_parts::field_ty(c.tcx, c.mir, f, args))
                                .needs_drop(c.tcx, env)
                    }) {
                        return None;
                    }
                }
                _ => return None,
            }
            moves.insert(from, *src);
        }
    }
    (!moves.is_empty()).then_some(moves)
}
