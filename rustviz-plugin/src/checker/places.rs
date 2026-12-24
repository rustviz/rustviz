//! One key per MIR place, irrespective of how the student spells it.
use super::*;
use mir::{LocalInfo, ProjectionElem as Projection, VarDebugInfoContents};
use rustc_middle::ty::TypeVisitableExt;

pub(crate) type Slot = usize;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub(crate) struct PlaceId {
    #[serde(serialize_with = "local_number")] pub local: Local,
    pub projection: Vec<Part>,
}
fn local_number<S: serde::Serializer>(local: &Local, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_u64(local.index() as u64)
}
impl PlaceId {
    pub fn root(local: Local) -> Self { Self { local, projection: vec![] } }
    pub fn contains(&self, child: &PlaceId) -> bool {
        self.local == child.local && child.projection.starts_with(&self.projection)
    }
    pub fn source(&self) -> rustviz_words::Place {
        rustviz_words::Place { local: self.local.index(), projection: self.projection.clone() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Storage { Binding, Argument, Temporary, Generated, Static, Return, Capture }
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Type {
    pub noun: Option<String>,
    pub spelling: String,
    pub copy: bool,
    pub assignment_type: Option<String>,
    pub reference: Option<How>,
    pub pointee_copy: bool,
    pub pointee_freeze: bool,
    pub indexed_noncopy: bool,
    pub outer: Option<usize>,
    pub mutable_inside: bool,
    pub needs_drop: bool,
    pub generic: bool,
    pub has_destructor: bool,
    pub nameable_parts: bool,
    pub is_box: bool,
    pub unit: bool,
    pub regions: Vec<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Variable {
    pub key: PlaceId,
    pub storage: Storage,
    /// The same written binding can have two places: the arm local
    /// and the pointee of rustc's reference while checking the guard.
    /// Keep the MIR place for dataflow and the common source identity
    /// for the column. The pointer itself is compiler storage.
    pub written:Option<Slot>,
    /// On the pointer itself, the local for which rustc made it.
    #[serde(skip)] pub guard_of:Option<Local>,
    pub label: String,
    pub name: Name,
    #[serde(serialize_with = "type_data")] pub ty: Rc<Type>,
    pub row: usize,
    pub generated: Written,
    pub parent: Option<Slot>,
    pub writable: bool,
    pub requires_mut: Option<bool>,
    pub can_move_out: bool,
    pub behind_ref: Option<How>,
    pub field: bool,
    /// Closures carry the debug binding on a projection of the environment.
    pub captured: Option<Slot>,
    /// Access to the captured binding in this body. A move closure
    /// can itself have a shared receiver without having borrowed it.
    pub capture: Option<How>,
    #[serde(skip)] pub static_def: Option<DefId>,
    #[serde(skip)] pub span: Span,
}
fn type_data<S: serde::Serializer>(ty: &Type, s: S) -> Result<S::Ok, S::Error> { ty.serialize(s) }
impl Variable {
    pub(super) fn dereferenced(&self)->String {
        if self.ty.is_box {format!("the value inside {}",self.name.text)}
        else {format!("what {} points to",self.name.text)}
    }
    pub fn root(&self) -> Slot { self.key.local.index() }
    pub fn temporary(&self) -> bool {
        matches!(self.storage, Storage::Temporary | Storage::Generated)
            || self.storage==Storage::Capture && self.captured.is_none()
    }
}

pub(super) struct Places<'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'tcx Body<'tcx>,
    pub raw: Vec<Place<'tcx>>,
    pub vars: Vec<Variable>,
    pub slots: std::collections::HashMap<Place<'tcx>, Slot>,
    paths: BTreeMap<PlaceId, Slot>,
    types: std::collections::HashMap<Ty<'tcx>, Rc<Type>>,
}

fn describe<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, ty: Ty<'tcx>) -> Type {
    let mut regions = BTreeSet::new();
    tcx.for_each_free_region(&ty, |r| {
        if let ty::ReVar(v) = r.kind() { regions.insert(v.index()); }
    });
    let mut reference = None;
    let mut outer = None;
    let mut has_destructor = false;
    let mut nameable_parts = false;
    let noun = match *ty.kind() {
        ty::Ref(r, _, m) => {
            if let ty::ReVar(v) = r.kind() { outer = Some(v.index()); }
            let how = if m.is_mut() { How::Mutable } else { How::Shared };
            reference = Some(how);
            Some(format!("{} reference", how.adjective()))
        }
        ty::Adt(def, _) => {
            has_destructor = def.has_dtor(tcx);
            if has_destructor {
                nameable_parts = def.all_fields().any(|f| f.vis.is_accessible_from(body.source.def_id(),tcx));
            }
            Some(tcx.item_name(def.did()).to_string())
        }
        ty::Tuple(parts) if parts.is_empty() => Some("unit value".into()),
        ty::Tuple(_) => Some("tuple".into()),
        ty::Slice(_) => Some("slice".into()),
        ty::Array(..) => Some("array".into()),
        ty::RawPtr(..) => Some("raw pointer".into()),
        ty::Closure(..) | ty::CoroutineClosure(..) => Some("closure".into()),
        ty::Coroutine(..) => Some("coroutine".into()),
        ty::FnDef(..) => Some("function".into()),
        ty::FnPtr(..) => Some("function pointer".into()),
        ty::Str => Some("str".into()),
        ty::Bool | ty::Char | ty::Uint(_) | ty::Int(_) | ty::Float(_) => Some(ty.to_string()),
        _ => None,
    };
    let t = tcx.erase_and_anonymize_regions(ty);
    let env = body.typing_env(tcx);
    let traits = tcx.lang_items().copy_trait().is_some() && !t.has_escaping_bound_vars();
    let copies = |ty| traits && tcx.type_is_copy_modulo_regions(env,ty);
    // A program without the core lang items can still have MIR. Never
    // query the Freeze trait there, including on a reference's target.
    let frozen = |x:Ty<'tcx>| traits && tcx.lang_items().freeze_trait().is_some()
        && (x.is_trivially_freeze() || tcx.is_freeze_raw(env.as_query_input(x)));
    let (pointee_copy,pointee_freeze) = match *t.kind() {
        ty::Ref(_,x,_) => (copies(x), frozen(x)),
        _ => (false,false),
    };
    let indexed_noncopy = matches!(*t.kind(), ty::Array(x,_) | ty::Slice(x) if !copies(x));
    let spelling=ty::print::with_forced_trimmed_paths!(t.to_string());
    Type {
        spelling,
        pointee_copy, pointee_freeze, indexed_noncopy, noun, reference, outer, has_destructor,nameable_parts,
        copy: copies(t),
        assignment_type: if traits && reference!=Some(How::Mutable) && !matches!(
            t.kind(),ty::Str|ty::Slice(_)|ty::Dynamic(..)|ty::Foreign(_)|ty::Error(_)|ty::Never
        ) {
            Some(match t.kind() {
                ty::Closure(..)|ty::CoroutineClosure(..) => "The closure type".into(),
                ty::Coroutine(..) => "The coroutine type".into(),
                ty::FnDef(..) => "The function item".into(),
                _ => t.to_string(),
            })
        } else {None},
        mutable_inside: traits && tcx.lang_items().freeze_trait().is_some() && !frozen(t),
        needs_drop: traits && t.needs_drop(tcx, env),
        generic: t.has_param() || t.has_aliases(),
        is_box: ty.is_box(),
        unit: ty.is_unit(),
        regions: regions.into_iter().collect(),
    }
}

impl<'tcx> Places<'tcx> {
    pub fn new(tcx: TyCtxt<'tcx>, body: &'tcx Body<'tcx>, syntax:&mut source::Surface<'tcx>,
               names_in_body:&crate::expr_visitor_utils::BindingNameCache) -> Self {
        let mut p = Self { tcx, body, raw: vec![], vars: vec![], slots: Default::default(), paths: Default::default(), types: Default::default() };
        let mut names = BTreeMap::new();
        let mut captures = Vec::new();
        for info in &body.var_debug_info {
            if let VarDebugInfoContents::Place(q) = info.value {
                if let Some(l) = q.as_local() { names.insert(l, info.name.to_string()); }
                else { captures.push((q,info.name.to_string())); }
            }
        }
        for (local, decl) in body.local_decls.iter_enumerated() {
            let span = decl.source_info.span;
            let key = PlaceId::root(local);
            let ty = p.ty(decl.ty);
            let arg = local.index() > 0 && local.index() <= body.arg_count;
            let named=names.get(&local).filter(|_|decl.is_user_variable() || arg);
            let origin=syntax.declaration(local,decl,named,names_in_body);
            let (storage, label) = if local == mir::RETURN_PLACE {
                (Storage::Return, "the return value".to_string())
            } else if let LocalInfo::StaticRef { def_id, .. } = *decl.local_info() {
                (Storage::Static, tcx.item_name(def_id).to_string())
            } else if let Some(id) = named {
                let storage = if origin.implicit { Storage::Generated }
                    else if arg { Storage::Argument } else { Storage::Binding };
                (storage, id.clone())
            } else if arg && local.index() == 1 && tcx.is_closure_like(body.source.def_id()) {
                (Storage::Capture, "closure".into())
            } else {
                (Storage::Temporary, format!("t₍{}₎", local.index()))
            };
            let unnamed = matches!(storage,Storage::Temporary|Storage::Generated|Storage::Capture);
            let text = if unnamed { format!("the temporary {}",ty.spelling) } else { label.clone() };
            let name = Name { text, var: (!unnamed).then(||label.clone()), place: Some(key.source()) };
            let id = p.add(Place::from(local), Variable {
                key, storage, written:None, guard_of:origin.guard_of, name, label, ty, field: false, captured:None, capture:None,
                static_def:match *decl.local_info() {LocalInfo::StaticRef{def_id,..}=>Some(def_id),_=>None},
                row:origin.row,generated:origin.generated, parent: None, span,
                writable: decl.mutability.is_mut(), requires_mut: crate::portable::uses_its_mut(body, local),
                can_move_out: true, behind_ref: None,
            });
            debug_assert_eq!(id, local.index());
        }
        // Debug projections and analysis MIR can carry distinct
        // inference-region identities. Intern both through PlaceId.
        // The environment may be passed by value, & or &mut. A mutable
        // environment alone says nothing about the mutability of a binding
        // in it. The checker tests both (MirBorrowckCtxt::is_mutable).
        let upvars = tcx.closure_captures(body.source.def_id().expect_local());
        for (q,label) in captures {
            if p.vars[q.local.index()].storage != Storage::Capture { continue; }
            let id = p.intern(q);
            let v = &mut p.vars[id];
            let (label,text)=if let Some(upvar) = q.projection.iter().find_map(|part| match part {
                Projection::Field(i, _) => upvars.get(i.index()),
                _ => None,
            }) {
                v.writable &= upvar.mutability.is_mut();
                v.capture=match upvar.info.capture_kind {
                    ty::UpvarCapture::ByRef(ty::BorrowKind::Immutable)=>Some(How::Shared),
                    ty::UpvarCapture::ByRef(_)=>Some(How::Mutable),
                    ty::UpvarCapture::ByUse|ty::UpvarCapture::ByValue=>None,
                };
                // Debug info joins captured fields with two underscores.
                // The projected HIR place keeps the actual field names.
                let root=upvar.get_root_variable();
                if names_in_body.binding_names(&tcx,root.owner).forwarded.get(&root)
                    .is_some_and(|&target|syntax.forward(id,target)) {continue}
                let field=upvar.to_string(tcx);
                let field=field.trim_start_matches('*');
                let tail=&field[field.find('.').unwrap_or(field.len())..];
                let heading=names_in_body.binding_name(&tcx,root);
                (field.to_owned(),format!("{}{tail}",crate::expr_visitor_utils::display_text(&heading)))
            } else {(label.clone(),label)};
            v.captured=Some(id);
            v.name.text=text;
            v.label=label.clone();
            v.name.var=Some(label);
            v.field=false;
        }
        syntax.headings(&mut p.vars,names_in_body);
        p
    }
    fn ty(&mut self, t: Ty<'tcx>) -> Rc<Type> {
        self.types.entry(t).or_insert_with(|| Rc::new(describe(self.tcx, self.body, t))).clone()
    }
    fn add(&mut self, place: Place<'tcx>, var: Variable) -> Slot {
        // Field projections embed an inferred type. Different occurrences
        // of the same field can have different region variables. They all
        // refer to the same storage and the same move path.
        if let Some(&id) = self.paths.get(&var.key) {
            self.slots.insert(place,id);
            let old = &mut self.vars[id].ty;
            if old.regions != var.ty.regions {
                let ty = Rc::make_mut(old);
                ty.regions.extend(&var.ty.regions);
                ty.regions.sort_unstable();
                ty.regions.dedup();
            }
            return id;
        }
        let id = self.vars.len();
        self.paths.insert(var.key.clone(),id);
        self.slots.insert(place, id);
        self.raw.push(place);
        self.vars.push(var);
        id
    }
    /// Insert each prefix once. Keep rustc's actual place throughout, even
    /// when a pattern has opened an opaque type.
    pub fn intern(&mut self, place: Place<'tcx>) -> Slot {
        if let Some(&slot) = self.slots.get(&place) { return slot; }
        let tcx = self.tcx;
        let mut slot = place.local.index();
        for e in place.projection {
            let base = self.raw[slot];
            let current = base.project_deeper(&[e], tcx);
            if let Some(&id) = self.slots.get(&current) { slot = id; continue; }
            let base_ty = base.ty(self.body, tcx);
            let ty = self.ty(current.ty(self.body, tcx).ty);
            let mut v = self.vars[slot].clone();
            v.parent = Some(slot);
            v.field = false;
            let part = match e {
                Projection::Field(field, _) => {
                    v.can_move_out &= !v.ty.has_destructor;
                    let mut label = field.index().to_string();
                    if let ty::Adt(def, _) = *base_ty.ty.kind() {
                        let variant = match base_ty.variant_index {
                            Some(i) => Some(def.variant(i)),
                            None => (!def.is_enum()).then(|| def.non_enum_variant()),
                        };
                        if let Some(data) = variant.and_then(|a| a.fields.get(field)) { label = data.name.to_string(); }
                    }
                    v.field = !v.key.projection.iter().any(|p| matches!(p, Part::Downcast(_) | Part::Index(_) | Part::ConstantIndex { .. } | Part::Subslice { .. }));
                    v.label = format!("{}.{label}", v.label);
                    if v.field {
                        v.name.text = if v.temporary() { format!("field {label} of {}",v.name.text) }
                        else {
                            let home=&self.vars[v.captured.unwrap_or_else(||v.root())];
                            let suffix=v.label.strip_prefix(&home.label).expect("member path");
                            format!("{}{suffix}",home.name.text)
                        };
                    } else if !matches!(v.key.projection.last(),Some(Part::Downcast(_))) || label!="0" {
                        v.name.text = format!("the field {label} of {}",v.name.text);
                    }
                    Part::Field(field.index())
                }
                Projection::Deref => {
                    if let Some(how) = v.ty.reference {
                        v.writable = how == How::Mutable && v.behind_ref != Some(How::Shared);
                        v.behind_ref = Some(if v.writable { How::Mutable } else { How::Shared });
                    }
                    v.can_move_out &= v.ty.is_box;
                    if v.storage != Storage::Static {
                        v.name.text=v.dereferenced();
                    }
                    Part::Deref
                }
                Projection::Downcast(_, i) => {
                    if let ty::Adt(def, _) = *base_ty.ty.kind() {
                        if let Some(variant) = def.variants().get(i) {
                            v.name.text = format!("the value inside {}", variant.name);
                        }
                    }
                    Part::Downcast(i.index())
                }
                Projection::Index(index) => {
                    v.can_move_out = false;
                    v.name.text = format!("an element of {}", v.name.text);
                    Part::Index(index.index())
                }
                Projection::ConstantIndex { offset, min_length, from_end } => {
                    if !matches!(base_ty.ty.kind(), ty::Array(..)) { v.can_move_out = false; }
                    v.name.text = format!("an element of {}", v.name.text);
                    Part::ConstantIndex { offset, min_length, from_end }
                }
                Projection::Subslice { from, to, from_end } => {
                    v.name.text = format!("a slice of {}", v.name.text);
                    Part::Subslice { from, to, from_end }
                }
                Projection::OpaqueCast(t) => Part::OpaqueCast(format!("{:x}", tcx.type_id_hash(tcx.erase_and_anonymize_regions(t)))),
                Projection::UnwrapUnsafeBinder(t) => Part::UnwrapUnsafeBinder(format!("{:x}", tcx.type_id_hash(tcx.erase_and_anonymize_regions(t)))),
            };
            v.key.projection.push(part);
            // RefForGuard records the exact binding even with equal
            // spellings in different arms. Only the implicit first
            // dereference disappears from the written place.
            v.guard_of=None;
            if let Some(bound)=self.vars[current.local.index()].guard_of {
                if let [Projection::Deref,rest @ ..] = current.projection.as_slice() {
                    let alias=self.intern(Place::from(bound).project_deeper(rest,tcx));
                    let target=&self.vars[alias];
                    v.written=Some(alias);
                    v.name=target.name.clone();
                    v.label=target.label.clone();
                    v.storage=target.storage;
                    v.field=false;
                    v.behind_ref=target.behind_ref;
                }
            }
            v.name.place = Some(v.key.source());
            v.ty = ty;
            slot = self.add(current, v);
        }
        slot
    }
}
