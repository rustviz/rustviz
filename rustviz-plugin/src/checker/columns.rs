//! Connect the plan's slots to source occurrences. Compiler identities
//! are needed here only. A page receives local body numbers, source
//! places and the final aliases of columns that share a label.
use super::{PlaceId, Point, Storage, Table};
use crate::drawing::{family, Plan};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustviz_page::code::{display_text, CodeLines};
use rustviz_page::{data::*, rows::ModelRow};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Default)]
pub(crate) struct DrawingColumns {
    pub links: super::tokens::Links,
    headers: HashMap<LocalDefId, ModelRow>,
    static_colours: HashMap<(DefId, Vec<super::Part>), u64>,
    columns: BTreeMap<u64, Column>,
}

struct Column {
    timeline: Timeline,
    places: Vec<PlaceId>,
    // Written destinations share this column. They do not participate
    // in the identity of the binding or the ancestry of its fields.
    destinations: Vec<PlaceId>,
    item: Option<DefId>,
}

impl DrawingColumns {
    /// Each closure inherits the outermost enclosing header once. Keep
    /// the actual source row distinct for adjacent or overlapping bodies.
    pub fn start(
        &mut self,
        tcx: super::TyCtxt<'_>,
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
                    col.places.iter().chain(&col.destinations).map(PlaceId::source).collect(),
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

/// Register each slot once, indexing guard aliases by written slot.
/// Calls are already keyed by point and scoped to one body.
pub(crate) fn register(
    file: &super::file::Source,
    code: &mut CodeLines,
    t: &Table,
    plan: &mut Plan,
    start: FunctionStart,
    counter: &mut usize,
    drawing: &mut DrawingColumns,
) -> BTreeMap<Point, Function> {
    use ResourceAccessPoint as Rap;
    let header = drawing.headers[&t.def.expect_local()];
    let mut groups = BTreeMap::new();
    let parents = plan.slots.iter().map(|&s| family(t, s)).collect::<Vec<_>>();
    let families: BTreeSet<_> = plan
        .slots
        .iter()
        .zip(&parents)
        .filter_map(|(&s, &p)| (s != p).then_some(p))
        .collect();
    let mut aliases = BTreeMap::<_, Vec<_>>::new();
    let mut destinations = BTreeMap::<_, Vec<_>>::new();
    for v in &t.vars {
        if let Some(s) = v.written {
            if v.storage == Storage::Indirect {
                destinations.entry(s).or_default().push(v.key.clone());
            } else {
                aliases.entry(s).or_default().push(&v.key);
            }
        }
    }
    for (c, &s) in plan.slots.iter().enumerate() {
        let v = &t.vars[s];
        let col = &mut plan.graph.columns[c];
        let mut hash = *counter as u64;
        if let Some(def) = v.static_def {
            // The address at a use adds one MIR dereference to the
            // item's own field path. It has no column in the source.
            let path = &v.key.projection[usize::from(v.incoming_static())..];
            let first = drawing.static_colours.entry((def, path.to_vec())).or_insert(hash);
            hash = rustviz_page::matching_hash(hash, *first);
        }
        *counter = hash as usize + 1;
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
        if families.contains(&s) {
            groups.insert(s, hash);
        }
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
        places.extend(aliases.remove(&s).into_iter().flatten().cloned());
        drawing.columns.insert(
            hash,
            Column {
                timeline: Timeline {
                    resource_access_point: rap,
                    start,
                    header,
                },
                places,
                destinations: destinations.remove(&s).unwrap_or_default(),
                item,
            },
        );
    }
    drawing.links.body(t, plan, file, code, counter)
}
