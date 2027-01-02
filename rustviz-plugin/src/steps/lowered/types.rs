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

fn result(tcx: TyCtxt<'_>, id: DefId, args: ty::GenericArgsRef<'_>) -> bool {
    !id.is_local() && tcx.get_diagnostic_item(sym::Result) == Some(id) && args.len() == 2
}

// Match the public contracts only. A user-written default allocator
// or an additional argument cannot stand for Global.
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
            ty::Tuple(ts) => {
                charge(ts.len())?;
                todo.extend(ts.iter());
                clauses.push((t, ts.iter().collect()));
            }
            ty::Adt(d, args) if d.did().is_local() => {
                let id = d.did();
                if !matches!(tcx.def_kind(id), DefKind::Enum | DefKind::Struct)
                    || !args.is_empty()
                    || tcx.generics_of(id).count() != 0
                    || !tcx.predicates_of(id).predicates.is_empty()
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
                    todo.extend_from_slice(&fields);
                    clauses.push((t, fields));
                }
            }
            ty::Adt(d, args) if result(tcx, d.did(), args) => {
                for arg in args {
                    let child = arg.as_type().ok_or(bad)?;
                    clauses.push((t, vec![child]));
                    todo.push(child);
                }
            }
            ty::Adt(d, args) if string(tcx, d, args) => {
                finite.insert(t);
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
            ty::Adt(d, args) if result(tcx, d.did(), args) => {
                self.put("Result<", at)?;
                self.read(tcx, file, args.type_at(0), at)?;
                self.put(", ", at)?;
                self.read(tcx, file, args.type_at(1), at)?;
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

pub(super) fn whole<'tcx>(tcx: TyCtxt<'tcx>, file: &File, t: Ty<'tcx>, at: Span) -> Check<Kind> {
    closed(tcx, t, at)?;
    let mut name = Name {
        text: String::new(),
        bytes: 0,
        definitions: vec![],
    };
    name.read(tcx, file, t, at)?;
    let env = ty::TypingEnv::fully_monomorphized();
    if !crate::steps::query::properties(tcx, env, t).is_sized() {
        return Err((Type, at));
    }
    let transfer = transfer(tcx, t, at)?;
    Ok(Kind::Value(Ground::Whole(Rc::new(Whole {
        name: name.text,
        definitions: name.definitions,
        transfer,
    }))))
}

fn transfer<'tcx>(tcx: TyCtxt<'tcx>, t: Ty<'tcx>, at: Span) -> Check<Transfer> {
    let env = ty::TypingEnv::fully_monomorphized();
    let props = crate::steps::query::properties(tcx, env, t);
    Ok(if props.needs_drop() {
        if props.is_copy() {
            return Err((Type, at));
        }
        if props.local_destructor() {
            Transfer::Destructor
        } else {
            Transfer::MoveWithDrop
        }
    } else if props.is_copy() {
        Transfer::Copy
    } else {
        Transfer::Move
    })
}

pub(in crate::steps) fn members<'tcx>(
    tcx: TyCtxt<'tcx>,
    owner: LocalDefId,
    t: Ty<'tcx>,
    base: Symbol,
    at: Span,
    variants: bool,
) -> Check<Vec<crate::steps::history::Member>> {
    use crate::steps::history::Member;
    let mut result = vec![];
    let record = if let ty::Ref(_, inner, _) = *t.kind() {
        inner
    } else {
        t
    };
    // Enumerate the projections of each type, then sort by projection
    // sequence. Only structurally exposed fields start another level.
    let mut queue = std::collections::VecDeque::new();
    let mut bytes = 0usize;
    if variants {
        let ty::Adt(d, _) = *record.kind() else {
            return Err((Projection, at));
        };
        if !d.is_enum() {
            return Err((Projection, at));
        }
        for (index, v) in d.variants().iter_enumerated() {
            let name = spelling(tcx, v.def_id, v.name);
            bytes = bytes
                .saturating_add(Member::OVERHEAD + base.as_str().len() + v.name.as_str().len());
            if bytes > Member::BYTES {
                return Err((MembersLimit(bytes), at));
            }
            let path = vec![index.index()];
            queue.push_back((record, path.clone(), format!("{name}."), true, Some(index)));
            result.push(Member {
                path,
                name,
                definition: Some(v.def_id.index.as_u32()),
                visible: false,
                transfer: None,
            });
        }
    } else {
        queue.push_back((record, vec![], String::new(), true, None))
    }
    while let Some((t, path, prefix, accessible, case)) = queue.pop_front() {
        let mut push = |i: usize,
                        inner: Ty<'tcx>,
                        definition: Option<DefId>,
                        component: String,
                        visible: bool|
         -> Check<()> {
            bytes = bytes
                .saturating_add(Member::OVERHEAD + base.as_str().len())
                .saturating_add(prefix.len())
                .saturating_add(component.trim_start_matches("r#").len());
            if bytes > Member::BYTES {
                return Err((MembersLimit(bytes), at));
            }
            let name = if let Some(v) = case {
                let variant = t.ty_adt_def().ok_or((Projection, at))?.variant(v);
                let head = spelling(tcx, variant.def_id, variant.name);
                let label = if variant.fields.len() == 1 && component == "0" {
                    head
                } else {
                    format!("{head}/{component}")
                };
                format!("({label})")
            } else {
                format!("{prefix}{component}")
            };
            let mut next = path.clone();
            next.push(i);
            let visible = accessible && visible;
            queue.push_back((inner, next.clone(), format!("{name}."), visible, None));
            result.push(Member {
                path: next,
                definition: definition.map(|id| id.index.as_u32()),
                name,
                transfer: Some(transfer(tcx, inner, at)?),
                visible,
            });
            Ok(())
        };
        match *t.kind() {
            ty::Adt(d, args)
                if !d.repr().packed()
                    && (case.is_some() || d.is_struct() && d.did().is_local()) =>
            {
                let fields = match case {
                    Some(index) => &d.variant(index).fields,
                    None => &d.non_enum_variant().fields,
                };
                for (i, field) in fields.iter().enumerate() {
                    push(
                        i,
                        field.ty(tcx, args),
                        Some(field.did),
                        spelling(tcx, field.did, field.name),
                        field.vis.is_accessible_from(owner.to_def_id(), tcx),
                    )?;
                }
            }
            ty::Tuple(parts) => {
                for (i, part) in parts.iter().enumerate() {
                    push(i, part, None, i.to_string(), true)?;
                }
            }
            _ => {}
        }
    }
    result.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(result)
}
