//! Register the columns already chosen by the drawing. These indices
//! let the code panel link a token to its binding without consulting MIR.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use rustc_hir::{self as hir,Expr,ExprKind,HirId,QPath, def::{DefKind,Res},def_id::{DefId,LocalDefId}};
use rustc_middle::{mir::{Local,Location},ty::TyCtxt};
use crate::{checker::{PlaceId,Table,Storage}, drawing::{Plan,explain::call_name}};
use crate::expr_visitor_utils::{fn_key,static_of_path,BindingNameCache};
use crate::svg_generator::data::*;
use rustviz_words::How;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct FunctionStart { pub body:DefId,pub line:usize }

pub(crate) fn declared_static(tcx:TyCtxt<'_>,owner:LocalDefId) -> Option<rustc_span::Ident> {
    if !matches!(tcx.def_kind(owner),DefKind::Static{..}) { return None; }
    tcx.hir_node_by_def_id(owner).ident()
}

#[derive(Default)]
pub struct DrawingColumns {
    pub(crate) occurrences: crate::annotated_source_gen::Occurrences,
    /// A captured field expression may be visited both with its declaring
    /// body's columns and with the closure's. Keep one annotation slot
    /// (source line, index, resolved by typed place) for that HIR access.
    pub(crate) field_tokens: HashMap<HirId, (usize, usize, bool)>,
    /// All non-function column RAPs registered across drawn bodies, keyed by hash.
    pub timelines: BTreeMap<u64, Timeline>,
    /// Owning body and unshifted function start line for each column hash.
    pub fn_source_lines: HashMap<u64, FunctionStart>,
    /// Shadow notes for shadowed variables (by column hash).
    pub shadow_notes: HashMap<u64, ShadowNote>,
    /// Compiler places represented by each column hash (multiple for shared columns).
    pub column_places: BTreeMap<u64, Vec<PlaceId>>,
    /// Synthetic compiler place for each temporary column hash.
    pub synthetic_places: BTreeMap<u64, PlaceId>,
    /// Function/call RAP by `(body_def, call_loc, operator)`.
    pub call_raps: BTreeMap<((u32, u32), Location, bool), ResourceAccessPoint>,
    /// Callee RAP by `(callee_def, operator, rc_call, is_method)`.
    pub callee_raps: BTreeMap<((u32, u32), bool, Option<RcCall>, bool), ResourceAccessPoint>,
    /// Macro RAP by macro `DefId`.
    pub macro_raps: BTreeMap<(u32, u32), ResourceAccessPoint>,
    /// Function/method/ctor/operator hashes by `fn_key(name)` (or raw operator name).
    pub functions: HashMap<String, u64>,
    /// Let-chain `(source_hash, binding_hash)` pairs drawn side-by-side.
    pub binding_columns: Vec<(u64, u64)>,
    /// clos1: the enclosing body's start line of each closure drawn inline
    /// (`facts::draws_inline`), by the closure's body: its columns are
    /// headed and laid out with that body's, to the right of them.
    pub inline_parents: HashMap<DefId, usize>,
}

impl DrawingColumns {
    /// Each column's header line: its body's start line, or for a closure
    /// drawn inline, the enclosing body's.
    pub fn fn_start_lines(&self) -> HashMap<u64, usize> {
        #[expect(clippy::disallowed_methods, reason = "copies into HashMap keyed by unique hash")]
        self.fn_source_lines
            .iter()
            .map(|(&h, start)| (h, self.inline_parents.get(&start.body).copied().unwrap_or(start.line)))
            .collect()
    }

    /// The page's columns: each one's body (its `DefIndex`) and places.
    pub(crate) fn places(&self) -> BTreeMap<u64, (u32, Vec<PlaceId>)> {
        let mut out: BTreeMap<u64, (u32, Vec<PlaceId>)> = BTreeMap::new();
        let body = |hash: &u64| self.fn_source_lines.get(hash).map(|start| start.body.index.as_u32());
        for (&hash, places) in &self.column_places {
            if let Some(body) = body(&hash) { out.insert(hash, (body, places.clone())); }
        }
        for (&hash, place) in &self.synthetic_places {
            if let Some(body) = body(&hash) { out.entry(hash).or_insert_with(|| (body, Vec::new())).1.push(place.clone()); }
        }
        out
    }

    pub(crate) fn get_or_alloc_fn_hash(&mut self, key: String, rap_hash_num: &mut usize) -> u64 {
        *self.functions.entry(key).or_insert_with(|| {
            let h = *rap_hash_num as u64;
            *rap_hash_num += 1;
            h
        })
    }
}

/// Per-body column index used by `single_body` and
/// `annotated_source_gen`.
#[derive(Default)]
pub struct BodyColumnIndex {
    /// Column name -> hash (non-fn columns in this body).
    pub by_name: BTreeMap<String, u64>,
    /// Column hash -> column name (non-fn columns in this body).
    pub hash_to_name: BTreeMap<u64, String>,
    /// Declaring HIR id -> `(hash, name)` for locals and parameters.
    pub by_hir: HashMap<HirId, (u64, String)>,
    /// MIR `Local` -> `(hash, name)` for locals, parameters, and temporaries.
    pub by_local: BTreeMap<Local, (u64, String)>,
    /// Static `DefId` -> `(hash, name)` for statics referenced in this body.
    pub by_static: HashMap<DefId, (u64, String)>,
    /// Column names suppressed by `// rustviz: skip`.
    pub skip_raps: HashSet<String>,
    /// Body-local `BodyBindings` declarations map (decl HirId -> MIR Local).
    pub declarations: HashMap<HirId, Local>,
    /// Column hashes that are struct groups or struct members.
    pub struct_or_member: HashSet<u64>,
    /// Number of `(temporary ...)` columns already registered in this body
    /// (shared between `register_body` for `for`-loop iterators and `finish_body`).
    pub temp_counter: usize,
}

impl BodyColumnIndex {
    /// Columns that draw multiple MIR locals (same-name bindings in disjoint scopes).
    /// Resolve a HIR `Res::Local(id)` to `(hash, name)` if registered.
    pub fn binding(&self, hir_id: HirId) -> Option<(u64, &str)> {
        if let Some((h, n)) = self.by_hir.get(&hir_id) {
            return Some((*h, n.as_str()));
        }
        let local = self.declarations.get(&hir_id)?;
        self.by_local.get(local).map(|(h, n)| (*h, n.as_str()))
    }

    /// Resolve a HIR path (`Res::Local`, `Res::Def(Static)`, or fn key) to its hash.
    pub fn path_hash(&self, path: &hir::Path<'_>, tcx: TyCtxt<'_>, drawing: &DrawingColumns) -> Option<u64> {
        match path.res {
            Res::Local(id) => self.binding(id).map(|(h, _)| h),
            Res::Def(DefKind::Static { .. }, def) => self.by_static.get(&def).map(|(h, _)| *h),
            _ => {
                let name = tcx.hir_name(path.segments[0].hir_id).as_str().to_owned();
                drawing.functions.get(&fn_key(&name)).copied()
            }
        }
    }

    /// Resolve a HIR place expression (`x`, `p.a`, `t.0`) to a registered column name.
    pub fn place_name(&self, expr: &Expr<'_>, tcx: TyCtxt<'_>) -> Option<String> {
        match expr.kind {
            ExprKind::Path(QPath::Resolved(_, p)) => match p.res {
                Res::Local(id) => self.binding(id).map(|(_, n)| n.to_owned()),
                _ if static_of_path(p).is_some() => static_of_path(p).map(|d| tcx.def_path_str(d)),
                _ => None,
            },
            ExprKind::Field(base, ident) => {
                let b = self.place_name(base, tcx)?;
                Some(format!("{b}.{}", ident.as_str()))
            }
            _ => None,
        }
    }
}

/// A column hash identifies exactly one root or named projection in one
/// body. The binding map is only for lighting up the matching code.
pub(crate) fn register(
    tcx:TyCtxt<'_>, t:&Table, plan:&mut Plan, start:FunctionStart, counter:&mut usize,
    drawing:&mut DrawingColumns, bindings:&BindingNameCache,
) -> BodyColumnIndex {
    use ResourceAccessPoint as Rap;
    let mut idx=BodyColumnIndex::default();
    let mut names=BTreeSet::new();
    let mut groups=BTreeMap::new();
    let families:BTreeSet<_>=plan.slots.iter().filter_map(|&s| {
        let parent=crate::drawing::family(t,s);
        (s!=parent).then_some(parent)
    }).collect();
    for (c,&s) in plan.slots.iter().enumerate() {
        let v=&t.vars[s];
        let hash=*counter as u64;
        *counter+=1;
        let col=&mut plan.graph.columns[c];
        let parent=crate::drawing::family(t,s);
        let field=s!=parent;
        let member_of=field.then(||groups[&parent]);
        let bind=t.source.bindings.get(&s).filter(|_|!field);
        let mut name=if let Some(group)=member_of {
            let prefix=&idx.hash_to_name[&group];
            let part=v.label.strip_prefix(&t.vars[parent].label).expect("field prefix");
            format!("{prefix}{part}")
        } else if let Some(b)=bind {
            bindings.binding_name(&tcx,b.id)
        } else if v.temporary() {
            idx.temp_counter+=1;
            temporary_label(idx.temp_counter)
        } else { col.name.clone() };
        if !names.insert(name.clone()) {
            let mut n=2;
            while !names.insert(crate::expr_visitor_utils::numbered_name(&name,n)) { n+=1; }
            name=crate::expr_visitor_utils::numbered_name(&name,n);
        }
        col.name.clone_from(&name);
        col.hash=hash;
        let pair=(hash,name.clone());
        if let Some(b)=bind {
            idx.declarations.insert(b.id,v.key.local);
            idx.by_hir.insert(b.id,pair.clone());
            if let Some(note)=bindings.binding_names(&tcx,b.id.owner).notes.get(&name) {
                drawing.shadow_notes.insert(hash,note.clone());
            }
        }
        if families.contains(&s) { groups.insert(s,hash); }
        if field || families.contains(&s) { idx.struct_or_member.insert(hash); }
        if let Some(def)=v.static_def.filter(|_|!field) { idx.by_static.insert(def,pair.clone()); }
        if v.parent.is_none() { idx.by_local.insert(v.key.local,pair); }
        idx.by_name.insert(name.clone(),hash);
        idx.hash_to_name.insert(hash,name.clone());
        let (is_mut,pointee_copy)=(v.writable,v.ty.pointee_copy);
        let rap=match v.ty.reference.filter(|_|v.storage!=Storage::Static) {
            Some(How::Shared)=>Rap::StaticRef(StaticRef { name,hash,is_mut,pointee_copy,member_of }),
            Some(How::Mutable)=>Rap::MutRef(MutRef { name,hash,is_mut,pointee_copy,member_of }),
            None if field || families.contains(&s) && v.storage!=Storage::Static =>
                Rap::Struct(Struct {name,hash,owner:member_of.unwrap_or(hash),is_mut,is_member:field,is_copy:v.ty.copy}),
            None=>Rap::Owner(Owner { name,hash,is_mut,is_copy:v.ty.copy, is_static:v.storage==Storage::Static,
                static_def:v.static_def,borrowed_via:None }),
        };
        drawing.timelines.insert(hash,Timeline { resource_access_point:rap });
        drawing.fn_source_lines.insert(hash,start);
        drawing.column_places.insert(hash,vec![v.key.clone()]);
    }
    let key=|d:DefId|(d.krate.as_u32(),d.index.as_u32());
    for (n,step) in t.steps.iter().enumerate() {
        let Some(call)=&step.call else { continue };
        let name=call_name(t,n);
        let hash=drawing.get_or_alloc_fn_hash(fn_key(&name),counter);
        if let Some(d)=call.callee.and_then(|d|tcx.opt_item_name(d)) {
            drawing.functions.entry(fn_key(d.as_str())).or_insert(hash);
        }
        let rap=Rap::Function(Function { name,hash,mir_result:false,mir_constructor:false,operator:call.operator,
            call_receiver:None,inline_closure:false,rc_call:None,written:Some(call.written.clone()),operator_phrase:None });
        drawing.call_raps.insert((key(t.def),t.graph.at(n),call.operator),rap.clone());
        if let Some(d)=call.macro_def { drawing.macro_raps.insert(key(d),rap.clone()); }
        if let Some(d)=call.callee { drawing.callee_raps.insert((key(d),call.operator,None,false),rap); }
    }
    idx
}
