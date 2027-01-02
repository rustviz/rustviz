//! Read the allowed types directly from the MIR declarations and
//! operands. There is no dependency on the source type graph. In
//! particular this reader must not inherit its names or its answers
//! to Copy, drop or the finite value question.
use super::*;
use crate::steps::words::{Transfer, Whole};
use rustc_span::{sym, Symbol};
use std::{collections::HashSet, rc::Rc};

pub(in crate::steps) fn spelling(tcx: TyCtxt<'_>, id: DefId, name: Symbol) -> String {
    if id.is_local() {
        let at = tcx.def_ident_span(id).unwrap_or_else(|| tcx.def_span(id));
        if rustc_span::Ident::new(name, at).is_raw_guess()
            || (!at.from_expansion()
                && tcx
                    .sess
                    .source_map()
                    .span_to_snippet(at)
                    .is_ok_and(|s| s == format!("r#{name}")))
        {
            return format!("r#{name}");
        }
    }
    name.as_str().to_owned()
}

fn string(tcx: TyCtxt<'_>, d: ty::AdtDef<'_>, args: ty::GenericArgsRef<'_>) -> bool {
    args.is_empty() && tcx.is_lang_item(d.did(), rustc_hir::LangItem::String)
}

// Match the public contracts only. A user-written default allocator
// or an additional argument cannot stand for Global.
pub(super) fn result(tcx: TyCtxt<'_>, d: ty::AdtDef<'_>) -> bool {
    use rustc_hir::LangItem::{ResultErr, ResultOk};
    d.is_enum()
        && d.variants().len() == 2
        && d.variants()
            .iter()
            .zip([ResultOk, ResultErr])
            .all(|(v, item)| tcx.is_lang_item(v.def_id, item))
}

fn library<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: DefId,
    args: ty::GenericArgsRef<'tcx>,
) -> Option<(&'static str, Ty<'tcx>)> {
    use rustc_hir::LangItem;
    if id.is_local() {
        return None;
    }
    let head = if args.len() == 1 && tcx.is_lang_item(id, LangItem::Option) {
        "Option"
    } else {
        if args.len() != 2 {
            return None;
        }
        let global = tcx.lang_items().global_alloc_ty()?;
        let ty::Adt(a, p) = args[1].as_type()?.kind() else {
            return None;
        };
        if a.did() != global || !p.is_empty() {
            return None;
        }
        if tcx.is_lang_item(id, LangItem::OwnedBox) {
            "Box"
        } else if tcx.get_diagnostic_item(sym::Vec) == Some(id) {
            "Vec"
        } else {
            return None;
        }
    };
    Some((head, args[0].as_type()?))
}

// Enumerate equations over compiler types. Each clause is sufficient
// for the type on its left. Even a field in an alternative which does
// not provide the first witness must eventually have a finite value.
fn closed<'tcx>(tcx: TyCtxt<'tcx>, root: Ty<'tcx>, at: Span) -> Check<()> {
    let mut todo = vec![root];
    let mut seen = HashSet::new();
    let mut finite = HashSet::new();
    let mut clauses = Vec::<(Ty<'tcx>, Vec<Ty<'tcx>>)>::new();
    let mut cost = 0usize;
    let bad = (Type, at);
    let mut charge = |n: usize| {
        cost = cost.saturating_add(n);
        if cost > 4096 {
            Err((TypeLimit(cost, 4096), at))
        } else {
            Ok(())
        }
    };
    // Use discovery order to charge the same prefixes even when
    // the graph is too large to finish.
    let mut i = 0;
    while let Some(&t) = todo.get(i) {
        i += 1;
        if !seen.insert(t) {
            continue;
        }
        charge(1)?;
        match *t.kind() {
            ty::Ref(_, pointee, mutability) => {
                if pointee.is_ref() || pointee.is_str() && mutability.is_mut() {
                    return Err(bad);
                }
                charge(1)?;
                todo.push(pointee);
                clauses.push((t, vec![pointee]));
            }
            ty::Str => {
                finite.insert(t);
            }
            ty::Slice(element) => {
                todo.push(element);
                finite.insert(t);
            }
            ty::Tuple(ts) => {
                charge(ts.len())?;
                todo.extend(ts.iter());
                clauses.push((t, ts.iter().collect()));
            }
            ty::Adt(d, args) if string(tcx, d, args) => {
                finite.insert(t);
            }
            ty::Adt(d, args) if result(tcx, d) => {
                let [ok, err] = args.as_slice() else {
                    return Err(bad);
                };
                for part in [ok, err] {
                    let field = part.as_type().ok_or(bad)?;
                    if field.walk().any(|x| x.as_region().is_some()) {
                        return Err(bad);
                    }
                    todo.push(field);
                    clauses.push((t, vec![field]));
                }
            }
            ty::Adt(d, args) if d.did().is_local() || args.is_empty() => {
                let id = d.did();
                if !matches!(tcx.def_kind(id), DefKind::Enum | DefKind::Struct)
                    || !args.is_empty()
                    || tcx.generics_of(id).count() != 0
                    || !tcx.predicates_of(id).predicates.is_empty()
                    || d.destructor(tcx).is_some()
                    || d.async_destructor(tcx).is_some()
                {
                    return Err(bad);
                }
                charge(d.variants().len())?;
                for v in d.variants() {
                    charge(v.fields.len())?;
                    let fields = v
                        .fields
                        .iter()
                        .map(|f| tcx.type_of(f.did).instantiate_identity().skip_norm_wip())
                        .collect::<Vec<_>>();
                    if fields.iter().any(|field| {
                        field.walk().any(|part| {
                            matches!(part.as_type().map(|t| t.kind()), Some(ty::Ref(..)))
                        })
                    }) {
                        return Err(bad);
                    }
                    todo.extend_from_slice(&fields);
                    clauses.push((t, fields));
                }
            }
            ty::Adt(d, args) => {
                let (head, element) = library(tcx, d.did(), args).ok_or(bad)?;
                todo.push(element);
                match head {
                    "Vec" | "Option" => {
                        finite.insert(t);
                    }
                    "Box" => clauses.push((t, vec![element])),
                    _ => return Err(bad),
                }
            }
            _ if scalar(tcx, t).is_some() => {
                finite.insert(t);
            }
            _ => return Err(bad),
        }
    }
    // Least fixed point by substitution, with at least one new
    // inhabited type per successful pass. The equation set is bounded.
    while finite.len() < seen.len() {
        let before = finite.len();
        clauses.retain(|(t, fields)| {
            if fields.iter().all(|f| finite.contains(f)) {
                finite.insert(*t);
            }
            !finite.contains(t)
        });
        if finite.len() == before {
            return Err(bad);
        }
    }
    Ok(())
}

// Print only the public type expression. Named stops are definition
// indices. Each descent emits at least one byte, so NAME bounds even
// the nesting of aliases that expand to a long tuple or library type.
struct Name {
    text: String,
    bytes: usize,
    definitions: Vec<u32>,
    invariant: Vec<bool>,
    below_mut: bool,
}

impl Name {
    fn put(&mut self, s: &str, at: Span) -> Check<()> {
        self.text.push_str(s);
        self.charge(s.len(), at)
    }

    fn charge(&mut self, bytes: usize, at: Span) -> Check<()> {
        self.bytes = self.bytes.saturating_add(bytes);
        let n = self.bytes;
        if n > 512 {
            return Err((TypeLimit(n, 512), at));
        }
        Ok(())
    }

    fn read<'tcx>(&mut self, tcx: TyCtxt<'tcx>, file: &File, t: Ty<'tcx>, at: Span) -> Check<()> {
        match *t.kind() {
            ty::Ref(_, pointee, m) => {
                self.invariant.push(self.below_mut);
                self.put(if m.is_mut() { "&mut " } else { "&" }, at)?;
                let previous = self.below_mut;
                self.below_mut |= m.is_mut();
                self.read(tcx, file, pointee, at)?;
                self.below_mut = previous;
                Ok(())
            }
            ty::Slice(item) => {
                self.put("[", at)?;
                self.read(tcx, file, item, at)?;
                self.put("]", at)
            }
            ty::Tuple(ts) => {
                self.put("(", at)?;
                for (n, field) in ts.iter().enumerate() {
                    if n > 0 {
                        self.put(", ", at)?;
                    }
                    self.read(tcx, file, field, at)?;
                }
                self.put(if ts.len() == 1 { ",)" } else { ")" }, at)
            }
            ty::Adt(d, _) if d.did().is_local() => {
                let index = d.did().index.as_u32();
                self.definitions.push(index);
                let title = file
                    .names
                    .get(&index)
                    .and_then(Option::as_ref)
                    .ok_or((Type, at))?;
                self.text.push_str(&title.text);
                self.charge(title.bytes, at)
            }
            ty::Adt(d, args) if string(tcx, d, args) => self.put("String", at),
            ty::Adt(d, args) if args.is_empty() => {
                self.put(&format!("::{}", tcx.def_path_str(d.did())), at)
            }
            ty::Adt(d, args) if result(tcx, d) => {
                self.put("Result<", at)?;
                for (i, part) in args.iter().enumerate() {
                    if i != 0 {
                        self.put(", ", at)?;
                    }
                    self.read(tcx, file, part.as_type().ok_or((Type, at))?, at)?;
                }
                self.put(">", at)
            }
            ty::Adt(d, args) => {
                let (head, element) = library(tcx, d.did(), args).ok_or((Type, at))?;
                self.put(&format!("{head}<"), at)?;
                self.read(tcx, file, element, at)?;
                self.put(">", at)
            }
            _ => self.put(&t.to_string(), at),
        }
    }
}

fn description<'tcx>(tcx: TyCtxt<'tcx>, file: &File, t: Ty<'tcx>, at: Span) -> Check<Name> {
    closed(tcx, tcx.erase_and_anonymize_regions(t), at)?;
    let mut name = Name {
        text: String::new(),
        bytes: 0,
        definitions: vec![],
        invariant: vec![],
        below_mut: false,
    };
    name.read(tcx, file, t, at)?;
    Ok(name)
}

pub(super) fn slice<'tcx>(tcx: TyCtxt<'tcx>, file: &File, t: Ty<'tcx>, at: Span) -> Check<Ground> {
    if !matches!(t.kind(), ty::Slice(_)) {
        return Err((Type, at));
    }
    let name = description(tcx, file, t, at)?;
    Ok(Ground::Slice(Rc::new(crate::steps::words::Slice {
        name: name.text,
        definitions: name.definitions,
        invariant: name.invariant,
    })))
}

pub(super) fn whole<'tcx>(tcx: TyCtxt<'tcx>, file: &File, t: Ty<'tcx>, at: Span) -> Check<Kind> {
    let name = description(tcx, file, t, at)?;
    let env = ty::TypingEnv::fully_monomorphized();
    let t = tcx.erase_and_anonymize_regions(t);
    if !t.is_sized(tcx, env) {
        return Err((Type, at));
    }
    let transfer = if t.needs_drop(tcx, env) {
        if tcx.type_is_copy_modulo_regions(env, t) {
            return Err((Type, at));
        }
        Transfer::MoveWithDrop
    } else if tcx.type_is_copy_modulo_regions(env, t) {
        Transfer::Copy
    } else {
        Transfer::Move
    };
    Ok(Kind::Value(Ground::Whole(Rc::new(Whole {
        name: name.text,
        definitions: name.definitions,
        invariant: name.invariant,
        transfer,
    }))))
}
