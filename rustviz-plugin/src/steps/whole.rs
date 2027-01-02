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

const GRAPH: usize = 4096;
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
    Address(bool),
    Tuple,
    Slice,
    Local(DefId),
    External(std::string::String),
    Result,
    String,
    Option,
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
            ty::Ref(_, inner, m) if !inner.is_ref() && !(m.is_mut() && inner.is_str()) => {
                self.charge(1, at)?;
                (Address(m.is_mut()), vec![vec![self.intern(*inner)]])
            }
            ty::Str => (Primitive, vec![]),
            ty::Slice(item) => (Slice, vec![vec![self.intern(*item)]]),
            ty::Tuple(fields) => {
                self.charge(fields.len(), at)?;
                (Tuple, vec![fields.iter().map(|t| self.intern(t)).collect()])
            }
            ty::Adt(d, args) => {
                let id = d.did();
                let items = tcx.lang_items();
                if Some(id) == items.string() && args.is_empty() {
                    (String, vec![])
                } else if tcx.is_diagnostic_item(Symbol::intern("Result"), id) && args.len() == 2 {
                    if t.walk().any(|a| a.as_region().is_some()) {
                        return Err(bad);
                    }
                    let success = self.intern(args[0].as_type().ok_or(bad)?);
                    let error = self.intern(args[1].as_type().ok_or(bad)?);
                    (Result, vec![vec![success], vec![error]])
                } else if id.is_local() || args.is_empty() {
                    if !(d.is_struct() || d.is_enum())
                        || !args.is_empty()
                        || d.all_fields().any(|field| {
                            field
                                .ty(tcx, args)
                                .walk()
                                .any(|arg| arg.as_type().is_some_and(Ty::is_ref))
                        })
                        || tcx.generics_of(id).count() != 0
                        || !d.predicates(tcx).predicates.is_empty()
                        || d.destructor(tcx).is_some()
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
                    let head = if id.is_local() {
                        Local(id)
                    } else {
                        External(format!("::{}", tcx.def_path_str(id)))
                    };
                    (head, choices)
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
                Head::Primitive | Head::String | Head::Option | Head::Vec | Head::Slice => {
                    ready.push(i)
                }
                Head::Tuple
                | Head::Local(_)
                | Head::External(_)
                | Head::Result
                | Head::Box
                | Head::Address(_) => {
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
    fn describe(&self, file: &File, at: Span) -> Check<(String, Vec<u32>, Vec<bool>)> {
        enum Piece {
            Node(usize, bool),
            Text(&'static str),
        }
        use Piece::*;
        let mut out = String::new();
        let mut definitions = vec![];
        let mut dates = 0;
        let mut invariant = vec![];
        let mut todo = vec![Node(0, false)];
        while let Some(piece) = todo.pop() {
            match piece {
                Text(s) => out.push_str(s),
                Node(i, inside_mut) => {
                    let node = &self.nodes[i];
                    match node.head {
                        Head::Primitive => out.push_str(&self.types[i].to_string()),
                        Head::String => out.push_str("String"),
                        Head::Address(mutable) => {
                            invariant.push(inside_mut);
                            out.push_str(if mutable { "&mut " } else { "&" });
                            todo.push(Node(node.choices[0][0], inside_mut || mutable));
                        }
                        Head::External(ref name) => out.push_str(name),
                        Head::Result => {
                            out.push_str("Result<");
                            todo.push(Text(">"));
                            todo.push(Node(node.choices[1][0], inside_mut));
                            todo.push(Text(", "));
                            todo.push(Node(node.choices[0][0], inside_mut));
                        }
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
                        Head::Slice => {
                            out.push('[');
                            todo.push(Text("]"));
                            todo.push(Node(node.choices[0][0], inside_mut));
                        }
                        Head::Tuple => {
                            out.push('(');
                            let fields = &node.choices[0];
                            todo.push(Text(if fields.len() == 1 { ",)" } else { ")" }));
                            for (j, &k) in fields.iter().enumerate().rev() {
                                todo.push(Node(k, inside_mut));
                                if j != 0 {
                                    todo.push(Text(", "));
                                }
                            }
                        }
                        Head::Vec | Head::Box | Head::Option => {
                            out.push_str(match node.head {
                                Head::Vec => "Vec<",
                                Head::Box => "Box<",
                                _ => "Option<",
                            });
                            todo.push(Text(">"));
                            todo.push(Node(node.choices[0][0], inside_mut));
                        }
                    }
                }
            }
            if out.len() - dates > NAME {
                return Err((Reason::TypeLimit(out.len() - dates, NAME), at));
            }
        }
        Ok((out, definitions, invariant))
    }
}

fn description<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    t: Ty<'tcx>,
    at: Span,
) -> Check<(String, Vec<u32>, Vec<bool>)> {
    let mut graph = Graph::default();
    graph.intern(tcx.erase_and_anonymize_regions(t));
    while let Some(&ty) = graph.types.get(graph.nodes.len()) {
        let node = graph.visit(tcx, ty, at)?;
        graph.nodes.push(node);
    }
    if !graph.inhabited() {
        return Err((Reason::Type, at));
    }
    graph.describe(file, at)
}

pub(super) fn slice<'tcx>(tcx: TyCtxt<'tcx>, file: &File, t: Ty<'tcx>, at: Span) -> Check<Ground> {
    if !t.is_slice() {
        return Err((Reason::Type, at));
    }
    let (name, definitions, invariant) = description(tcx, file, t, at)?;
    Ok(Ground::Slice(Rc::new(super::words::Slice {
        name,
        definitions,
        invariant,
    })))
}

pub(super) fn classify<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    env: TypingEnv<'tcx>,
    t: Ty<'tcx>,
    at: Span,
) -> Check<Kind> {
    let (name, definitions, invariant) = description(tcx, file, t, at)?;
    let t = tcx.erase_and_anonymize_regions(t);
    if !t.is_sized(tcx, env) {
        return Err((Reason::Type, at));
    }
    let transfer = match (
        tcx.type_is_copy_modulo_regions(env, t),
        t.needs_drop(tcx, env),
    ) {
        (true, false) => Transfer::Copy,
        (false, false) => Transfer::Move,
        (false, true) => Transfer::MoveWithDrop,
        (true, true) => return Err((Reason::Type, at)),
    };
    Ok(Kind::Value(Ground::Whole(Rc::new(Whole {
        name,
        definitions,
        invariant,
        transfer,
    }))))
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
