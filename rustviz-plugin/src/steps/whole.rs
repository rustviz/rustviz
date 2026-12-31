//! The closed types that may travel as a single value. This is the
//! shared type language, not an account of what happened to a value.
//! Each reader supplies its own compiler type and typing environment.
use super::{
    words::{Ground, Transfer, Whole},
    Check, Kind, Reason, Span, TyCtxt,
};
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, Ty, TypingEnv};
use rustc_span::{sym, Ident, Symbol};
use std::{collections::HashMap, rc::Rc};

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
    Tuple,
    Local(DefId),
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
                    (Local(id), choices)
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
                Head::Tuple | Head::Local(_) | Head::Box => {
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
    fn describe(&self, tcx: TyCtxt<'tcx>, at: Span) -> Check<(String, Vec<u32>)> {
        enum Piece {
            Node(usize),
            Text(&'static str),
        }
        use Piece::*;
        let mut out = String::new();
        let mut definitions = vec![];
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
                            let name = local_path(tcx, id);
                            if matches!(name.as_str(), "Box" | "Vec" | "String" | "Option")
                                || rustc_hir::PrimTy::from_name(tcx.item_name(id)).is_some()
                            {
                                out.push_str("crate::");
                            }
                            out.push_str(&name);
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
            if out.len() > NAME {
                return Err((Reason::TypeLimit(out.len(), NAME), at));
            }
        }
        Ok((out, definitions))
    }
}

pub(super) fn classify<'tcx>(
    tcx: TyCtxt<'tcx>,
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
    let (name, definitions) = graph.describe(tcx, at)?;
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
        transfer,
    }))))
}
