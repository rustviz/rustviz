//! Connect the plan's slots to source occurrences. Compiler identities
//! are needed here only. A page receives local body numbers, source
//! places and the final aliases of columns that share a label.
use super::{PlaceId, Point, Storage, Table};
use crate::drawing::{explain::call_name, family, Plan};
use crate::expr_visitor_utils::{display_text, fn_key, static_of_path};
use rustc_hir::{
    self as hir,
    def::{DefKind, Res},
    def_id::{DefId, LocalDefId},
    Expr, ExprKind, HirId, QPath,
};
use rustc_middle::ty::TyCtxt;
use rustviz_page::{data::*, rows::ModelRow};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(crate) fn declared_static(tcx: TyCtxt<'_>, owner: LocalDefId) -> Option<rustc_span::Ident> {
    if !matches!(tcx.def_kind(owner), DefKind::Static { .. }) {
        return None;
    }
    tcx.hir_node_by_def_id(owner).ident()
}

#[derive(Default)]
pub(crate) struct DrawingColumns {
    pub occurrences: crate::annotated_source_gen::Occurrences,
    /// One HIR access can be visited in the declaring body and the closure.
    pub field_tokens: HashMap<HirId, (usize, usize, bool)>,
    pub functions: HashMap<String, u64>,
    headers: HashMap<LocalDefId, ModelRow>,
    columns: BTreeMap<u64, Column>,
}

struct Column {
    timeline: Timeline,
    places: Vec<PlaceId>,
    item: Option<DefId>,
}

impl DrawingColumns {
    /// Each closure inherits the outermost enclosing header once. Keep
    /// the actual source row distinct for adjacent or overlapping bodies.
    pub fn start(
        &mut self,
        tcx: TyCtxt<'_>,
        owner: LocalDefId,
        row: usize,
        closure: bool,
    ) -> FunctionStart {
        let line = ModelRow(row);
        let header = if closure {
            tcx.opt_parent(owner.to_def_id())
                .and_then(|p| p.as_local())
                .and_then(|p| self.headers.get(&p).copied())
        } else {
            None
        };
        self.headers.insert(owner, header.unwrap_or(line));
        FunctionStart {
            body: BodyId(owner.local_def_index.as_u32()),
            line,
        }
    }

    pub fn root(&self, hash: u64) -> bool {
        self.columns
            .get(&hash)
            .is_some_and(|c| c.places.iter().any(|p| p.projection.is_empty()))
    }

    pub fn contains(&self, hash: u64) -> bool {
        self.columns.contains_key(&hash)
    }

    pub fn finish(self) -> Columns {
        let aliases = aliases(&self.columns);
        let mut out = Columns {
            aliases,
            ..Default::default()
        };
        for (id, col) in self.columns {
            out.places.insert(
                id,
                (
                    col.timeline.start.body,
                    col.places.iter().map(PlaceId::source).collect(),
                ),
            );
            out.timelines.insert(id, col.timeline);
        }
        out
    }
}

/// A displayed label is sufficient only when it occurs once. Use body
/// and place as the tie breaker, keeping projection names under their
/// actual parent even if another column uses the same prefix.
fn aliases(columns: &BTreeMap<u64, Column>) -> BTreeMap<u64, String> {
    let mut labels = BTreeMap::<String, Vec<u64>>::new();
    let mut by_body = BTreeMap::<BodyId, Vec<(usize, u64)>>::new();
    for (&hash, col) in columns {
        let name = display_text(col.timeline.resource_access_point.name());
        labels.entry(name).or_default().push(hash);
        if let Some(depth) = col.places.iter().map(|p| p.projection.len()).min() {
            by_body
                .entry(col.timeline.start.body)
                .or_default()
                .push((depth, hash));
        }
    }
    let mut ids = BTreeMap::new();
    for (name, mut group) in labels.into_iter().filter(|(_, g)| g.len() > 1) {
        group.sort_by_cached_key(|hash| {
            let col = &columns[hash];
            let key = match col.item {
                Some(def) => format!("static{}:{}", def.krate.as_u32(), def.index.as_u32()),
                None => serde_json::to_string(&col.places).unwrap(),
            };
            (col.timeline.start.body, key, *hash)
        });
        for (n, hash) in group.into_iter().enumerate() {
            ids.insert(
                hash,
                format!("{name}@b{}_p{n}", columns[&hash].timeline.start.body.0),
            );
        }
    }
    if ids.is_empty() {
        return ids;
    }
    for body in by_body.values_mut() {
        body.sort_unstable();
        for (i, &(depth, hash)) in body.iter().enumerate() {
            if depth == 0 {
                continue;
            }
            let col = &columns[&hash];
            let parent = body[..i].iter().rev().find(|(d, h)| {
                *d < depth
                    && col
                        .places
                        .iter()
                        .all(|p| columns[h].places.iter().any(|parent| parent.contains(p)))
            });
            let Some((_, parent)) = parent else { continue };
            let Some(parent_id) = ids.get(parent) else {
                continue;
            };
            let name = display_text(col.timeline.resource_access_point.name());
            let base = display_text(columns[parent].timeline.resource_access_point.name());
            if let Some(suffix) = name.strip_prefix(&base).filter(|s| s.starts_with('.')) {
                ids.insert(hash, format!("{parent_id}{suffix}"));
            }
        }
    }
    ids
}

#[derive(Default)]
pub(crate) struct BodyColumnIndex {
    pub by_name: BTreeMap<String, u64>,
    by_hir: HashMap<HirId, (u64, String)>,
    pub by_static: HashMap<DefId, u64>,
}

impl BodyColumnIndex {
    pub fn binding(&self, id: HirId) -> Option<(u64, &str)> {
        self.by_hir.get(&id).map(|(h, n)| (*h, n.as_str()))
    }

    pub fn path_hash(
        &self,
        path: &hir::Path<'_>,
        tcx: TyCtxt<'_>,
        drawing: &DrawingColumns,
    ) -> Option<u64> {
        match path.res {
            Res::Local(id) => self.binding(id).map(|(h, _)| h),
            Res::Def(DefKind::Static { .. }, d) => self.by_static.get(&d).copied(),
            _ => drawing
                .functions
                .get(&fn_key(tcx.hir_name(path.segments[0].hir_id).as_str()))
                .copied(),
        }
    }

    pub fn place_name(&self, expr: &Expr<'_>, tcx: TyCtxt<'_>) -> Option<String> {
        match expr.kind {
            ExprKind::Path(QPath::Resolved(_, p)) => match p.res {
                Res::Local(id) => self.binding(id).map(|(_, n)| n.to_owned()),
                _ => static_of_path(p).map(|d| tcx.def_path_str(d)),
            },
            ExprKind::Field(base, ident) => Some(format!(
                "{}.{}",
                self.place_name(base, tcx)?,
                ident.as_str()
            )),
            _ => None,
        }
    }
}

/// Register each slot once, indexing guard aliases by written slot.
/// Calls are already keyed by point and scoped to one body.
pub(crate) fn register(
    tcx: TyCtxt<'_>,
    t: &Table,
    plan: &mut Plan,
    start: FunctionStart,
    counter: &mut usize,
    drawing: &mut DrawingColumns,
) -> (BodyColumnIndex, BTreeMap<Point, Function>) {
    use ResourceAccessPoint as Rap;
    let header = drawing.headers[&t.def.expect_local()];
    let mut idx = BodyColumnIndex::default();
    let mut groups = BTreeMap::new();
    let parents = plan.slots.iter().map(|&s| family(t, s)).collect::<Vec<_>>();
    let families: BTreeSet<_> = plan
        .slots
        .iter()
        .zip(&parents)
        .filter_map(|(&s, &p)| (s != p).then_some(p))
        .collect();
    let mut guards = BTreeMap::<_, Vec<_>>::new();
    for v in &t.vars {
        if let Some(s) = v.written {
            guards.entry(s).or_default().push(&v.key);
        }
    }
    let mut allocate = || {
        let h = *counter as u64;
        *counter += 1;
        h
    };
    for (c, &s) in plan.slots.iter().enumerate() {
        let v = &t.vars[s];
        let col = &mut plan.graph.columns[c];
        let hash = allocate();
        col.hash = hash;
        let parent = parents[c];
        let field = s != parent;
        let member_of = field.then(|| groups[&parent]);
        if let Some(group) = member_of.filter(|_| v.temporary()) {
            let suffix = v
                .label
                .strip_prefix(&t.vars[parent].label)
                .expect("field prefix");
            col.name = format!(
                "{}{suffix}",
                drawing.columns[&group]
                    .timeline
                    .resource_access_point
                    .name()
            );
        }
        let name = col.name.clone();
        if let Some(bind) = t
            .source
            .bindings
            .get(&s)
            .filter(|_| !field && !v.temporary())
        {
            idx.by_hir.insert(bind.id, (hash, name.clone()));
        }
        if families.contains(&s) {
            groups.insert(s, hash);
        }
        if let Some(def) = v.static_def.filter(|_| !field) {
            idx.by_static.insert(def, hash);
        }
        idx.by_name.insert(name.clone(), hash);
        let kind = if v.storage == Storage::Static && !field {
            ColumnKind::Static
        } else if v.storage != Storage::Static && v.ty.reference.is_some() {
            ColumnKind::Reference
        } else {
            ColumnKind::Value
        };
        let root = kind == ColumnKind::Value && families.contains(&s);
        let group = member_of.or_else(|| root.then_some(hash));
        let item = v
            .static_def
            .filter(|_| group.is_none() && kind != ColumnKind::Reference);
        let rap = Rap::Column {
            name,
            hash,
            kind,
            group,
        };
        let mut places = vec![v.key.clone()];
        places.extend(guards.remove(&s).into_iter().flatten().cloned());
        drawing.columns.insert(
            hash,
            Column {
                timeline: Timeline {
                    resource_access_point: rap,
                    start,
                    header,
                },
                places,
                item,
            },
        );
    }
    let mut calls = BTreeMap::new();
    for (n, step) in t.steps.iter().enumerate() {
        let Some(call) = &step.call else { continue };
        let name = call_name(t, n);
        let hash = *drawing
            .functions
            .entry(fn_key(&name))
            .or_insert_with(&mut allocate);
        if let Some(d) = call.callee.and_then(|d| tcx.opt_item_name(d)) {
            drawing.functions.entry(fn_key(d.as_str())).or_insert(hash);
        }
        calls.insert(n, Function { name, hash });
    }
    (idx, calls)
}
