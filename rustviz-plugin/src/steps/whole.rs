//! The closed types that may travel as a single value. This is the
//! source type graph. The MIR reader checks the language and
//! reconstructs the type independently in lowered/types.
use super::{
    words::{Ground, Transfer, Whole},
    Check, DefKind, File, Kind, Reason, Span, TyCtxt,
};
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, Ty, TypingEnv};
use rustc_span::{sym, Ident, Symbol};
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

pub(super) const GRAPH: usize = 4096;
const NAME: usize = 512;

// A Symbol has no raw prefix. Recover it at the definition, keeping
// the resolved name even if a macro supplied the span. For an external
// variant (Some or None) the definition need not have local source.
pub(super) fn spelling(tcx: TyCtxt<'_>, id: DefId, name: Symbol) -> String {
    if !id.is_local() {
        return name.to_string();
    }
    let span = tcx.def_ident_span(id).unwrap_or_else(|| tcx.def_span(id));
    let ident = Ident::new(name, span);
    if ident.is_raw_guess()
        || (!span.from_expansion()
            && tcx
                .sess
                .source_map()
                .span_to_snippet(span)
                .is_ok_and(|s| s.strip_prefix("r#") == Some(name.as_str())))
    {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

// Retain the same anonymous components and disambiguators as
// DefPath::to_string_no_crate_verbose, including on a raw module.
fn local_path(tcx: TyCtxt<'_>, mut id: DefId) -> String {
    let mut parts = Vec::new();
    loop {
        let key = tcx.def_key(id);
        let Some(index) = key.parent else { break };
        let data = key.disambiguated_data;
        let part = match key.get_opt_name() {
            Some(name) => {
                let s = spelling(tcx, id, name);
                if data.disambiguator == 0 {
                    s
                } else {
                    format!("{s}#{}", data.disambiguator)
                }
            }
            None => data.as_sym(true).to_string(),
        };
        parts.push(part);
        id.index = index;
    }
    parts.reverse();
    parts.join("::")
}

enum Head {
    Primitive,
    Tuple,
    Local(DefId),
    String,
    Option,
    Result,
    Box,
    Vec,
}

struct Node {
    head: Head,
    // One product per variant. Library types expose just their
    // argument, never the implementation's private fields.
    choices: Vec<Vec<usize>>,
}

#[derive(Default)]
struct Graph<'tcx> {
    ids: HashMap<Ty<'tcx>, usize>,
    types: Vec<Ty<'tcx>>,
    nodes: Vec<Node>,
    cost: usize,
}

impl<'tcx> Graph<'tcx> {
    fn intern(&mut self, t: Ty<'tcx>) -> usize {
        *self.ids.entry(t).or_insert_with(|| {
            let i = self.types.len();
            self.types.push(t);
            i
        })
    }

    fn charge(&mut self, n: usize, span: Span) -> Check<()> {
        self.cost = self.cost.saturating_add(n);
        if self.cost > GRAPH {
            return Err((Reason::TypeLimit(self.cost, GRAPH), span));
        }
        Ok(())
    }

    fn visit(&mut self, tcx: TyCtxt<'tcx>, t: Ty<'tcx>, at: Span) -> Check<Node> {
        use Head::*;
        let bad = (Reason::Type, at);
        self.charge(1, at)?;
        let (head, choices) = match t.kind() {
            ty::Bool
            | ty::Char
            | ty::Int(_)
            | ty::Uint(_)
            | ty::Float(ty::FloatTy::F32 | ty::FloatTy::F64) => (Primitive, vec![]),
            ty::Tuple(fields) => {
                self.charge(fields.len(), at)?;
                (Tuple, vec![fields.iter().map(|t| self.intern(t)).collect()])
            }
            ty::Adt(d, args) => {
                let id = d.did();
                let items = tcx.lang_items();
                if id.is_local() {
                    if !(d.is_struct() || d.is_enum())
                        || !args.is_empty()
                        || tcx.generics_of(id).count() != 0
                        || !d.predicates(tcx).predicates.is_empty()
                        || d.async_destructor(tcx).is_some()
                    {
                        return Err(bad);
                    }
                    self.charge(d.variants().len(), at)?;
                    let mut choices = vec![];
                    for v in d.variants() {
                        self.charge(v.fields.len(), at)?;
                        choices.push(
                            v.fields
                                .iter()
                                .map(|f| self.intern(f.ty(tcx, args)))
                                .collect(),
                        );
                    }
                    (Local(id), choices)
                } else if tcx.is_diagnostic_item(sym::Result, id) && args.len() == 2 {
                    let ok = self.intern(args[0].as_type().ok_or(bad)?);
                    let err = self.intern(args[1].as_type().ok_or(bad)?);
                    (Result, vec![vec![ok], vec![err]])
                } else if Some(id) == items.string() && args.is_empty() {
                    (String, vec![])
                } else {
                    let head = if Some(id) == items.option_type() && args.len() == 1 {
                        Option
                    } else {
                        if args.len() != 2
                            || !matches!(args[1].as_type().map(|t| t.kind()),
                                Some(ty::Adt(a,p)) if Some(a.did()) == items.global_alloc_ty() && p.is_empty())
                        {
                            return Err(bad);
                        }
                        if Some(id) == items.owned_box() {
                            Box
                        } else if tcx.is_diagnostic_item(sym::Vec, id) {
                            Vec
                        } else {
                            return Err(bad);
                        }
                    };
                    let element = self.intern(args[0].as_type().ok_or(bad)?);
                    (head, vec![vec![element]])
                }
            }
            _ => return Err(bad),
        };
        Ok(Node { head, choices })
    }

    // A back edge is neither evidence for nor against a finite value.
    // A product wakes its parent when its last required child becomes
    // possible. A node need wake its dependents only once.
    fn inhabited(&self) -> bool {
        let mut waiting = vec![vec![]; self.nodes.len()];
        let mut products = vec![];
        let mut ready = vec![];
        for (i, node) in self.nodes.iter().enumerate() {
            match node.head {
                Head::Primitive | Head::String | Head::Option | Head::Vec => ready.push(i),
                Head::Tuple | Head::Local(_) | Head::Box | Head::Result => {
                    for fields in &node.choices {
                        if fields.is_empty() {
                            ready.push(i);
                        } else {
                            for &field in fields {
                                waiting[field].push(products.len());
                            }
                            products.push((i, fields.len()));
                        }
                    }
                }
            }
        }
        let mut found = vec![false; self.nodes.len()];
        while let Some(i) = ready.pop() {
            if std::mem::replace(&mut found[i], true) {
                continue;
            }
            for &k in &waiting[i] {
                let (parent, n) = &mut products[k];
                *n -= 1;
                if *n == 0 {
                    ready.push(*parent);
                }
            }
        }
        found.into_iter().all(|b| b)
    }

    // Expand tuple and library arguments, stopping at *nominal* types.
    // Even a tiny DAG of type aliases can have an enormous spelling.
    fn describe(&self, file: &File, at: Span) -> Check<(String, Vec<u32>)> {
        enum Piece {
            Node(usize),
            Text(&'static str),
        }
        use Piece::*;
        let mut out = String::new();
        let mut definitions = vec![];
        let mut dates = 0;
        let mut todo = vec![Node(0)];
        while let Some(piece) = todo.pop() {
            match piece {
                Text(s) => out.push_str(s),
                Node(i) => {
                    let node = &self.nodes[i];
                    match node.head {
                        Head::Primitive => out.push_str(&self.types[i].to_string()),
                        Head::String => out.push_str("String"),
                        Head::Local(id) => {
                            definitions.push(id.index.as_u32());
                            let title = file
                                .names
                                .get(&id.index.as_u32())
                                .and_then(Option::as_ref)
                                .ok_or((Reason::Type, at))?;
                            dates += title.text.len() - title.bytes;
                            out.push_str(&title.text);
                        }
                        Head::Tuple => {
                            out.push('(');
                            let fields = &node.choices[0];
                            todo.push(Text(if fields.len() == 1 { ",)" } else { ")" }));
                            for (j, &k) in fields.iter().enumerate().rev() {
                                todo.push(Node(k));
                                if j != 0 {
                                    todo.push(Text(", "));
                                }
                            }
                        }
                        Head::Result => {
                            out.push_str("Result<");
                            todo.push(Text(">"));
                            todo.push(Node(node.choices[1][0]));
                            todo.push(Text(", "));
                            todo.push(Node(node.choices[0][0]));
                        }
                        Head::Vec | Head::Box | Head::Option => {
                            out.push_str(match node.head {
                                Head::Vec => "Vec<",
                                Head::Box => "Box<",
                                _ => "Option<",
                            });
                            todo.push(Text(">"));
                            todo.push(Node(node.choices[0][0]));
                        }
                    }
                }
            }
            if out.len() - dates > NAME {
                return Err((Reason::TypeLimit(out.len() - dates, NAME), at));
            }
        }
        Ok((out, definitions))
    }
}

pub(super) fn classify<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    env: TypingEnv<'tcx>,
    t: Ty<'tcx>,
    at: Span,
) -> Check<Kind> {
    let mut graph = Graph::default();
    graph.intern(t);
    while let Some(&ty) = graph.types.get(graph.nodes.len()) {
        let node = graph.visit(tcx, ty, at)?;
        graph.nodes.push(node);
    }
    if !graph.inhabited() {
        return Err((Reason::Type, at));
    }
    let (name, definitions) = graph.describe(file, at)?;
    if !crate::steps::query::properties(tcx, env, t).is_sized() {
        return Err((Reason::Type, at));
    }
    let transfer = transfer(tcx, env, t, at)?;
    Ok(Kind::Value(Ground::Whole(Rc::new(Whole {
        name,
        definitions,
        transfer,
    }))))
}

fn transfer<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: TypingEnv<'tcx>,
    t: Ty<'tcx>,
    at: Span,
) -> Check<Transfer> {
    let props = crate::steps::query::properties(tcx, env, t);
    Ok(match (props.is_copy(), props.needs_drop()) {
        (true, false) => Transfer::Copy,
        (false, false) => Transfer::Move,
        (false, true) if props.local_destructor() => Transfer::Destructor,
        (false, true) => Transfer::MoveWithDrop,
        (true, true) => return Err((Reason::Type, at)),
    })
}

/// A tuple position is identified by the parent type and index.
/// A tuple struct also has a declaration at that index. In particular,
/// the visibility of its numbered fields can differ.
pub(super) struct Component<'tcx> {
    pub name: Symbol,
    pub declaration: Option<DefId>,
    pub ty: Ty<'tcx>,
}

pub(super) fn component<'tcx>(tcx: TyCtxt<'tcx>, t: Ty<'tcx>, i: usize) -> Option<Component<'tcx>> {
    projected(tcx, t, None, i)
}

pub(super) fn projected<'tcx>(
    tcx: TyCtxt<'tcx>,
    t: Ty<'tcx>,
    variant: Option<usize>,
    i: usize,
) -> Option<Component<'tcx>> {
    match *t.kind() {
        ty::Tuple(items) if variant.is_none() => Some(Component {
            ty: *items.get(i)?,
            name: Symbol::intern(&i.to_string()),
            declaration: None,
        }),
        ty::Adt(d, args) => {
            let def = match variant {
                Some(k) if d.is_enum() => d.variants().raw.get(k)?,
                None if d.is_struct() && d.did().is_local() => d.non_enum_variant(),
                _ => return None,
            };
            let f = def.fields.raw.get(i)?;
            Some(Component {
                ty: f.ty(tcx, args),
                name: f.name,
                declaration: Some(f.did),
            })
        }
        _ => None,
    }
}

/// Unfold records and tuples along field edges only. A repeated type
/// denotes another subtree. Bound the sum of expanded names before
/// visiting the descendants, even for a very small shared type graph.
/// In particular a reference to a packed field might be unaligned.
pub(super) fn members<'tcx>(
    tcx: TyCtxt<'tcx>,
    owner: rustc_hir::def_id::LocalDefId,
    t: Ty<'tcx>,
    name: Symbol,
    at: Span,
    variants: bool,
) -> Check<Vec<super::history::Member>> {
    use super::history::Member;
    let mut result = Vec::new();
    let mut bytes = 0usize;
    let mut charge = |prefix: &str, field: Symbol| -> Check<()> {
        bytes = bytes
            .saturating_add(name.as_str().len())
            .saturating_add(prefix.len())
            .saturating_add(field.as_str().len())
            .saturating_add(Member::OVERHEAD);
        if bytes > Member::BYTES {
            return Err((Reason::MembersLimit(bytes), at));
        }
        Ok(())
    };
    let mut stack = vec![(t.peel_refs(), Vec::new(), String::new(), true, None, 0)];
    let env = TypingEnv::non_body_analysis(tcx, owner);
    while let Some((record, mut path, mut prefix, visible, case, i)) = stack.pop() {
        if matches!(*record.kind(),ty::Adt(d,_) if d.repr().packed()) {
            continue;
        }
        if variants && path.is_empty() {
            let ty::Adt(d, _) = *record.kind() else {
                return Err((Reason::Pattern, at));
            };
            if !d.is_enum() {
                return Err((Reason::Pattern, at));
            }
            let Some(v) = d.variants().raw.get(i) else {
                continue;
            };
            charge("", v.name)?;
            stack.push((record, vec![], String::new(), true, None, i + 1));
            path.push(i);
            let label = spelling(tcx, v.def_id, v.name);
            result.push(Member {
                path: path.clone(),
                name: label.clone(),
                definition: Some(v.def_id.index.as_u32()),
                visible: false,
                transfer: None,
            });
            prefix = format!("{label}.");
            stack.push((record, path, prefix, true, Some(i), 0));
            continue;
        }
        let Some(f) = projected(tcx, record, case, i) else {
            continue;
        };
        charge(&prefix, f.name)?;
        let suffix = f
            .declaration
            .map_or_else(|| i.to_string(), |d| spelling(tcx, d, f.name));
        let field = if let Some(k) = case {
            let tag = prefix.strip_suffix('.').ok_or((Reason::Pattern, at))?;
            let d = record.ty_adt_def().ok_or((Reason::Pattern, at))?;
            if d.variants().raw[k].fields.len() == 1 && suffix == "0" {
                format!("({tag})")
            } else {
                format!("({tag}/{suffix})")
            }
        } else {
            format!("{prefix}{suffix}")
        };
        stack.push((record, path.clone(), prefix, visible, case, i + 1));
        path.push(i);
        let visible = visible
            && f.declaration.is_none_or(|id| {
                tcx.visibility(id)
                    .is_accessible_from(owner.to_def_id(), tcx)
            });
        let t = f.ty;
        result.push(Member {
            path: path.clone(),
            name: field.clone(),
            definition: f.declaration.map(|d| d.index.as_u32()),
            visible,
            transfer: Some(transfer(tcx, env, t, at)?),
        });
        stack.push((t, path, format!("{field}."), visible, None, 0));
    }
    Ok(result)
}

// The date belongs to the page. The spelling limit is charged on
// the type expression, before adding dates. Removing a comment or
// hiding an earlier row cannot affect admission by changing a digit.
#[derive(PartialEq, Eq)]
pub(super) struct Title {
    pub text: String,
    pub bytes: usize,
}

// A type path need not distinguish the type and value namespaces
// of *ancestors*. A module m and a function m may both own an X.
// Include every struct and enum, even if only one reaches a heading.
pub(super) fn names(tcx: TyCtxt<'_>, file: &File) -> BTreeMap<u32, Option<Title>> {
    let mut groups = BTreeMap::<String, Vec<_>>::new();
    for d in tcx.hir_crate_items(()).definitions() {
        if !matches!(tcx.def_kind(d), DefKind::Struct | DefKind::Enum) {
            continue;
        }
        let id = d.to_def_id();
        let group = tcx.def_path(id).to_string_no_crate_verbose();
        let mut name = local_path(tcx, id);
        if matches!(
            name.as_str(),
            "Box" | "Vec" | "String" | "Option" | "Result"
        ) || rustc_hir::PrimTy::from_name(tcx.item_name(id)).is_some()
        {
            name.insert_str(0, "crate::");
        }
        groups.entry(group).or_default().push((id, name));
    }
    let mut names = BTreeMap::new();
    for mut group in groups.into_values() {
        if group.len() == 1 {
            let (id, name) = group.pop().unwrap();
            names.insert(
                id.index.as_u32(),
                Some(Title {
                    bytes: name.len(),
                    text: name,
                }),
            );
            continue;
        }
        let mut lines = BTreeMap::<usize, usize>::new();
        let mut sites = BTreeMap::<(usize, usize), usize>::new();
        let mut located = Vec::new();
        for (id, name) in group {
            let point = tcx
                .def_ident_span(id)
                .filter(|&s| !s.from_expansion())
                .and_then(|s| file.site(s))
                .map(|s| {
                    let row = s.first;
                    let col = file.text[file.lines[s.first - 1]..s.start]
                        .encode_utf16()
                        .count()
                        + 1;
                    *lines.entry(row).or_default() += 1;
                    *sites.entry((row, col)).or_default() += 1;
                    (row, col)
                });
            located.push((id, name, point));
        }
        for (id, name, point) in located {
            let title = point.and_then(|(row, col)| {
                if lines[&row] == 1 {
                    Some(format!("{name} (L{row})"))
                } else if sites[&(row, col)] == 1 {
                    Some(format!("{name} (L{row}, C{col})"))
                } else {
                    None
                }
            });
            names.insert(
                id.index.as_u32(),
                title.map(|text| Title {
                    bytes: name.len(),
                    text,
                }),
            );
        }
    }
    names
}
