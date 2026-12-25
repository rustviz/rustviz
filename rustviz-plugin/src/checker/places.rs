//! One key per MIR place, irrespective of how the student spells it.
use super::*;
use mir::{LocalInfo, ProjectionElem as Projection, VarDebugInfoContents};
use rustc_middle::ty::{TypeVisitableExt, TypeFoldable, TypeSuperFoldable};
use rustviz_words::{Binding, TypeName, TypeForm as Form};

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
pub(crate) enum Storage {
    Binding, Argument, Temporary, Generated, Static, Return, Capture,
    /// A written destination reached through an unnamed address.
    /// It has an assignment, but no binding or lifetime of its own.
    Indirect,
}
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Type {
    pub noun: Option<TypeName>,
    pub spelling: TypeName,
    pub copy: bool,
    pub assignment_type: Option<TypeName>,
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
    /// for the column. The pointer itself is compiler storage. A
    /// projected assignment also shares its written base's column,
    /// without making the base the target of the store.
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
    /// Only a binding has a `mut` declaration. An environment
    /// receiver can restrict writes independently of that declaration.
    pub binding: Option<Binding>,
    pub can_move_out: bool,
    pub behind_ref: Option<How>,
    /// True only when this place lies behind a reference written in the
    /// source, excluding the compiler's closure-environment reference.
    pub behind_source_ref: bool,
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
    pub(super) fn dereferenced(&self,vars:&[Variable])->String {
        if self.ty.is_box {return self.name.inside().text}
        let mut start=self;
        while start.capture.is_none() && start.written.is_none() &&
            start.key.projection.last()==Some(&Part::Deref) {
            let Some(base)=start.parent.map(|p|&vars[p]) else {break};
            if base.ty.reference.is_none() || base.static_address() {break;}
            start=base;
        }
        if start.key==self.key {self.name.pointed_to().text}
        else {start.name.transitively_pointed_to().text}
    }
    /// rustc represents each use of a static by a scratch address.
    /// Only its first dereference denotes the item in the source.
    pub fn static_address(&self)->bool {
        self.static_def.is_some() && self.parent.is_none()
    }

    pub fn static_item(&self)->bool {
        self.static_def.is_some() && self.key.projection==[Part::Deref]
    }

    /// A struct or tuple field that can be named at the end of its
    /// binding, even when no expression in the body mentions it.
    pub fn named_field(&self)->bool {
        self.field && !self.temporary() && self.captured.is_none() && self.name.var.is_some()
    }

    pub fn borrowed_capture(&self, slot: Slot) -> bool {
        self.captured == Some(slot) && self.behind_ref.is_some() && !self.can_move_out && !self.ty.copy
    }

    pub fn root(&self) -> Slot { self.key.local.index() }
    pub fn temporary(&self) -> bool {
        matches!(self.storage, Storage::Temporary | Storage::Generated)
            || self.storage==Storage::Capture && self.captured.is_none()
    }
}

pub(crate) struct Capture {
    name:Name,
    pub mode:rustviz_words::Captured,
    pub subjects:Vec<(Name,Span)>,
    label:String,
    fields:Vec<usize>,
}

/// Use the actual projected HIR place. The debug spelling joins
/// fields with two underscores and loses the dereferences.
fn describe_capture<'tcx>(tcx:TyCtxt<'tcx>,names_in_body:&names::BindingNameCache,
                          upvar:&ty::CapturedPlace<'tcx>,ty:&Type)->Capture {
    use rustviz_words::{Captured,Method};
    let root=upvar.get_root_variable();
    let heading=names_in_body.binding_name(&tcx,root);
    let mut text=Name::from(super::names::display_text(&heading));
    let mut label=tcx.hir_name(root).to_string();
    let place=&upvar.place;
    // Rust field access auto-dereferences the base. Only
    // dereferences following the last field name the referent.
    let mut fields=vec![];
    let mut tail=0;
    for (i,p) in place.projections.iter().enumerate() {
        use rustc_middle::hir::place::ProjectionKind::*;
        match p.kind {
            Field(index, variant) => {
                fields.push(index.index());
                let field=match *place.ty_before_projection(i).kind() {
                    ty::Adt(def,_) => names::member(tcx,&def.variant(variant).fields[index]),
                    ty::Tuple(_) => index.index().to_string(),
                    _ => unreachable!(),
                };
                label.push('.');
                label.push_str(&field);
                text.text.push('.');
                text.text.push_str(&field);
                tail=i+1;
            }
            Deref | OpaqueCast | UnwrapUnsafeBinder => {}
            Index | Subslice => unreachable!(),
        }
    }
    let mut depth=0;
    for (i,p) in place.projections.iter().enumerate().skip(tail) {
        if p.kind!=rustc_middle::hir::place::ProjectionKind::Deref {continue}
        if place.ty_before_projection(i).is_box() {
            for _ in 0..depth {text=text.pointed_to();}
            text=text.inside();
            depth=0;
        } else {depth+=1;}
    }
    if depth>1 && ty.reference.is_none() {
        text=text.transitively_pointed_to();
    } else {
        for _ in 0..depth {text=text.pointed_to();}
    }
    text.var=Some(label.clone());
    let mode=match upvar.info.capture_kind {
        ty::UpvarCapture::ByRef(ty::BorrowKind::Immutable)=>Captured::Reference(How::Shared),
        ty::UpvarCapture::ByRef(_)=>Captured::Reference(How::Mutable),
        ty::UpvarCapture::ByUse|ty::UpvarCapture::ByValue=>
            Captured::Value(if ty.copy {Method::Copy} else {Method::Move}),
    };
    let subjects=match upvar.info.capture_kind {
        ty::UpvarCapture::ByRef(ty::BorrowKind::UniqueImmutable)=>vec![],
        _=>vec![(text.clone(),upvar.get_path_span(tcx))],
    };
    Capture {name:text,mode,label,fields,subjects}
}

pub(super) struct Places<'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'tcx Body<'tcx>,
    pub raw: Vec<Place<'tcx>>,
    pub vars: Vec<Variable>,
    pub slots: std::collections::HashMap<Place<'tcx>, Slot>,
    paths: BTreeMap<PlaceId, Slot>,
    statics: std::collections::HashMap<(DefId,Vec<Part>), Slot>,
    types: std::collections::HashMap<Ty<'tcx>, Rc<Type>>,
}

// Type syntax comes from the type tree. Never use the diagnostic path of
// a local item, or the debug representation of a closure or constructor.
struct Spelling<'tcx>(TyCtxt<'tcx>);

fn syntax(s: &str) -> TypeName {
    TypeName::of(Form::Rust(s.parse().unwrap_or_else(|_| panic!("not a type: {s}"))))
}

impl<'tcx> Spelling<'tcx> {
    fn item(&self, id:DefId) -> rustviz_words::RustType {
        let name=self.0.item_name(id);
        let raw=name.is_reserved(||rustc_span::edition::Edition::Edition2024) && name.can_be_raw();
        if raw {format!("r#{name}").parse().unwrap()} else {name.as_str().parse().unwrap()}
    }

    fn constant(&self, c:ty::Const<'tcx>)->rustviz_words::ConstExpr {
        let s=match c.kind() {
            ty::ConstKind::Param(p)=>p.name.to_string(),
            ty::ConstKind::Unevaluated(uv) if uv.def.is_local()=>{
                self.0.sess.source_map().span_to_snippet(self.0.def_span(uv.def)).unwrap_or_else(|_|c.to_string())
            }
            _=>ty::print::with_no_trimmed_paths!(c.to_string()),
        };
        s.parse().unwrap_or_else(|_|panic!("const:{s}"))
    }

    fn named(&self,id:DefId,args:ty::GenericArgsRef<'tcx>)->Form {
        use rustviz_words::Parameter as P;
        let args=self.0.generics_of(id).own_args_no_defaults(self.0,args);
        let args=args.iter().map(|arg|match arg.kind() {
            ty::GenericArgKind::Type(t)=>P::Type(self.spell(t)),
            ty::GenericArgKind::Const(n)=>P::Const(self.constant(n)),
            ty::GenericArgKind::Lifetime(_)=>P::Erased,
        }).collect();
        Form::Apply(self.item(id),args)
    }

    fn opaque(&self,id:DefId,args:ty::GenericArgsRef<'tcx>)->String {
        use ty::print::{FmtPrinter,PrettyPrinter};
        let mut p=FmtPrinter::new(self.0,rustc_hir::def::Namespace::TypeNS);
        ty::print::with_no_trimmed_paths!(p.pretty_print_opaque_impl_type(id,args)).unwrap();
        p.into_buffer()
    }

    fn spell(&self,t:Ty<'tcx>)->TypeName {
        let how=|m:mir::Mutability| if m.is_mut() {How::Mutable} else {How::Shared};
        let bounds=|s:String|Form::Trait(s.parse().unwrap_or_else(|_|panic!("bounds:{s}")));
        let form=match *t.kind() {
            ty::Adt(d,args)=>self.named(d.did(),args),
            ty::Foreign(id)=>Form::Apply(self.item(id),vec![]),
            ty::Tuple(elements)=>Form::Elements(elements.iter().map(|x|self.spell(x)).collect()),
            ty::Ref(_,x,m)=>Form::Through(how(m),self.spell(x)),
            ty::RawPtr(x,m)=>Form::Pointer(how(m),self.spell(x)),
            ty::Array(x,n)=>Form::ArrayOf(self.spell(x),self.constant(n)),
            ty::Slice(x)=>Form::SliceOf(self.spell(x)),
            ty::Closure(..)|ty::CoroutineClosure(..)=>Form::Closure,
            ty::Coroutine(..)|ty::CoroutineWitness(..)=>Form::Coroutine,
            ty::FnDef(..)=>Form::Function,
            ty::Pat(x,pat)=>Form::Pattern(self.spell(x),format!("{pat:?}").parse().unwrap()),
            ty::UnsafeBinder(..)=>Form::UnsafeBinder(ty::print::with_no_trimmed_paths!(t.to_string()).parse().unwrap()),
            ty::Alias(a)=>match a.kind {
                ty::Free {def_id}=>self.named(def_id,a.args),
                ty::Opaque {def_id}=>bounds(self.opaque(def_id,a.args)),
                ty::Projection {def_id} if self.0.opt_rpitit_info(def_id).is_some()=>
                    bounds(self.opaque(def_id,a.args)),
                ty::Projection {def_id}|ty::Inherent {def_id}=>{
                    let owner=self.spell(a.args.type_at(0));
                    let via=matches!(a.kind,ty::Projection {..}).then(||
                        TypeName::of(self.named(self.0.parent(def_id),a.args)));
                    Form::Associated(owner,via,TypeName::of(self.named(def_id,a.args)))
                }
            },
            ty::Dynamic(..)=>bounds(self.bound(t)),
            ty::FnPtr(..)=>return syntax(&self.bound(t)),
            ty::Param(p) if p.name.as_str().starts_with("impl") && p.name.as_str().contains(char::is_whitespace)=>bounds(p.name.to_string()),
            ty::Never|ty::Str|ty::Bool|ty::Char|ty::Float(_)|ty::Uint(_)|ty::Int(_)|ty::Param(_)|
            ty::Placeholder(_)|ty::Bound(..)|ty::Error(_)|ty::Infer(_)=>return syntax(&t.to_string()),
        };
        TypeName::of(form)
    }

    // Keep rustc's binding of named regions across a complete function
    // signature, including the ABI, safety and higher-ranked parameters.
    fn bound(&self,t:Ty<'tcx>)->String {
        let folded=t.fold_with(&mut Spelling(self.0));
        ty::print::with_no_trimmed_paths!(folded.to_string())
    }
}

impl<'tcx> ty::TypeFolder<TyCtxt<'tcx>> for Spelling<'tcx> {
    fn cx(&self) -> TyCtxt<'tcx> { self.0 }

    fn fold_ty(&mut self, t: Ty<'tcx>) -> Ty<'tcx> {
        let name = match t.kind() {
            ty::Closure(..) | ty::CoroutineClosure(..) => "closure",
            ty::Coroutine(..) | ty::CoroutineWitness(..) => "coroutine",
            ty::FnDef(..) => "function",
            ty::Alias(ty::AliasTy { kind:ty::Opaque{def_id},args,.. })=>{
                let name=format!("({})",self.opaque(*def_id,args));
                return Ty::new_param(self.0,0,rustc_span::Symbol::intern(&name));
            }
            _ => return t.super_fold_with(self),
        };
        Ty::new_param(self.0, 0, rustc_span::Symbol::intern(name))
    }
}

/// True only when no shared-access mutation is reachable through `x`,
/// including across heap indirections (`Box`, `Rc`, `Arc`, `Vec`, ...),
/// nested references, local struct fields, or opaque trait/generic types.
/// Recursive type cycles (e.g. `Box<Node>`) are accepted once visited.
fn deeply_frozen<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: ty::TypingEnv<'tcx>,
    x: Ty<'tcx>,
    depth: usize,
    seen: &mut std::collections::HashSet<Ty<'tcx>>,
) -> bool {
    if depth == 0 || x.has_escaping_bound_vars() {
        return false;
    }
    let x = tcx.erase_and_anonymize_regions(x);
    if !(x.is_trivially_freeze() || tcx.is_freeze_raw(env.as_query_input(x))) {
        return false;
    }
    if !seen.insert(x) {
        return true;
    }
    match *x.kind() {
        ty::Bool
        | ty::Char
        | ty::Int(_)
        | ty::Uint(_)
        | ty::Float(_)
        | ty::Str
        | ty::Never
        | ty::FnDef(..)
        | ty::FnPtr(..) => true,
        ty::Ref(_, inner, _)
        | ty::Array(inner, _)
        | ty::Slice(inner)
        | ty::Pat(inner, _) => deeply_frozen(tcx, env, inner, depth - 1, seen),
        ty::Tuple(elems) => elems
            .iter()
            .all(|e| deeply_frozen(tcx, env, e, depth - 1, seen)),
        ty::Adt(def, args) => {
            args.types()
                .all(|a| deeply_frozen(tcx, env, a, depth - 1, seen))
                && (!def.did().is_local()
                    || def.all_fields().all(|f| {
                        let raw = tcx.type_of(f.did).instantiate(tcx, args);
                        let field_ty = tcx
                            .try_normalize_erasing_regions(env, raw)
                            .unwrap_or_else(|_| raw.skip_norm_wip());
                        deeply_frozen(tcx, env, field_ty, depth - 1, seen)
                    }))
        }
        ty::Closure(_, args) => {
            deeply_frozen(tcx, env, args.as_closure().tupled_upvars_ty(), depth - 1, seen)
        }
        ty::CoroutineClosure(_, args) => deeply_frozen(
            tcx,
            env,
            args.as_coroutine_closure().tupled_upvars_ty(),
            depth - 1,
            seen,
        ),
        ty::Coroutine(_, args) => deeply_frozen(
            tcx,
            env,
            args.as_coroutine().tupled_upvars_ty(),
            depth - 1,
            seen,
        ),
        _ => false,
    }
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
            Some(TypeName::of(Form::Reference(how)))
        }
        ty::Adt(def, _) => {
            has_destructor = def.has_dtor(tcx);
            if has_destructor {
                nameable_parts = def.all_fields().any(|f| f.vis.is_accessible_from(body.source.def_id(),tcx));
            }
            Some(TypeName::of(Form::Rust(Spelling(tcx).item(def.did()))))
        }
        ty::Tuple(parts) if parts.is_empty() => Some(TypeName::of(Form::UnitValue)),
        ty::Tuple(_) => Some(TypeName::of(Form::Tuple)),
        ty::Slice(_) => Some(TypeName::of(Form::Slice)),
        ty::Array(..) => Some(TypeName::of(Form::Array)),
        ty::RawPtr(..) => Some(TypeName::of(Form::RawPointer)),
        ty::Closure(..) | ty::CoroutineClosure(..) => Some(TypeName::of(Form::Closure)),
        ty::Coroutine(..) => Some(TypeName::of(Form::Coroutine)),
        ty::FnDef(..) => Some(TypeName::of(Form::Function)),
        ty::FnPtr(..) => Some(TypeName::of(Form::FunctionPointer)),
        ty::Str => Some(syntax("str")),
        ty::Bool | ty::Char | ty::Uint(_) | ty::Int(_) | ty::Float(_) => Some(syntax(&ty.to_string())),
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
        ty::Ref(_,x,_) => (
            copies(x),
            traits
                && tcx.lang_items().freeze_trait().is_some()
                && deeply_frozen(tcx, env, x, 32, &mut std::collections::HashSet::new()),
        ),
        _ => (false,false),
    };
    let indexed_noncopy = matches!(*t.kind(), ty::Array(x,_) | ty::Slice(x) if !copies(x));
    let spelling = Spelling(tcx).spell(t);
    Type {
        pointee_copy, pointee_freeze, indexed_noncopy, noun, reference, outer, has_destructor,nameable_parts,
        copy: copies(t),
        assignment_type: if traits && reference!=Some(How::Mutable) && !matches!(
            t.kind(),ty::Str|ty::Slice(_)|ty::Dynamic(..)|ty::Foreign(_)|ty::Error(_)|ty::Never
        ) {
            Some(match t.kind() {
                ty::Closure(..)|ty::CoroutineClosure(..) => TypeName::of(Form::ClosureType),
                ty::Coroutine(..) => TypeName::of(Form::CoroutineType),
                ty::FnDef(..) => TypeName::of(Form::FunctionItem),
                _ => spelling.clone(),
            })
        } else {None},
        spelling,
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
               sources:&Sources<'tcx>) -> Self {
        let names_in_body=&sources.names;
        let mut p = Self { tcx, body, raw: vec![], vars: vec![], slots: Default::default(), paths: Default::default(), statics: Default::default(), types: Default::default() };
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
            let name = if unnamed {
                Name::temporary(&ty.spelling, key.source())
            } else {
                Name { text: label.clone(), var: Some(label.clone()), place: Some(key.source()) }
            };
            let id = p.add(Place::from(local), Variable {
                key, storage, written:None, guard_of:origin.guard_of, name, label, ty, field: false, captured:None, capture:None,
                static_def:match *decl.local_info() {LocalInfo::StaticRef{def_id,..}=>Some(def_id),_=>None},
                row:origin.row,generated:origin.generated, parent: None, span,
                writable: decl.mutability.is_mut(),
                binding: matches!(storage, Storage::Binding | Storage::Argument).then(|| {
                    if decl.mutability.is_mut() {
                        Binding::Mutable { used: crate::checker::session::uses_mut(body, local) }
                    } else { Binding::Fixed }
                }),
                can_move_out: true, behind_ref: None, behind_source_ref: false,
            });
            debug_assert_eq!(id, local.index());
        }
        // Debug projections and analysis MIR can carry distinct
        // inference-region identities. Intern both through PlaceId.
        // The environment may be passed by value, & or &mut. A mutable
        // environment alone says nothing about the mutability of a binding
        // in it. The checker tests both (MirBorrowckCtxt::is_mutable).
        let upvars = tcx.closure_captures(body.source.def_id().expect_local());
        // Debug records link a captured name to a local. Only
        // closure_captures enumerates every captured place.
        syntax.captures=upvars.iter().map(|upvar| {
            let ty=p.ty(upvar.place.ty());
            describe_capture(tcx,names_in_body,upvar,&ty)
        }).collect();
        for (q,label) in captures {
            if p.vars[q.local.index()].storage != Storage::Capture { continue; }
            let id = p.intern(q);
            let v = &mut p.vars[id];
            let (label,text)=if let Some(field) = q.projection.iter().find_map(|part| match part {
                Projection::Field(i, _) if i.index()<upvars.len() => Some(i.index()),
                _ => None,
            }) {
                let upvar=upvars[field];
                let mutable = upvar.mutability.is_mut();
                v.writable &= mutable;
                v.binding = upvar.place.projections.is_empty().then_some(
                    if mutable { Binding::Mutable { used:None } } else { Binding::Fixed }
                );
                v.capture=match syntax.captures[field].mode {
                    rustviz_words::Captured::Reference(how)=>Some(how),
                    rustviz_words::Captured::Value(_)=>None,
                };
                v.behind_source_ref = upvar.place.projections.iter().enumerate().any(|(i, p)| {
                    p.kind == rustc_middle::hir::place::ProjectionKind::Deref
                        && !upvar.place.ty_before_projection(i).is_box()
                });
                let root=upvar.get_root_variable();
                if names_in_body.binding_names(&tcx,root.owner).forwarded.get(&root)
                    .is_some_and(|&target|syntax.forward(id,target)) {continue}
                let described=&syntax.captures[field];
                syntax.tokens.capture(id,root,described.fields.clone());
                (described.label.clone(),described.name.text.clone())
            } else {(label.clone(),label)};
            v.captured=Some(id);
            v.name.text=text;
            v.label=label.clone();
            v.name.var=Some(label);
            v.field=false;
        }
        // A unique capture of a fixed binding writes through the
        // reference. The environment field may cover several referents.
        for (i,c) in syntax.captures.iter_mut().enumerate() {
            if !c.subjects.is_empty() {continue}
            for u in sources.writes.of(tcx,body.source.def_id().expect_local()).iter().filter(|u|u.field==i) {
                let slot=p.intern(u.place);
                c.subjects.push((p.vars[slot].name.clone(),u.span));
            }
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
            let current_ty = current.ty(self.body, tcx).ty;
            let ty = self.ty(current_ty);
            let mut v = self.vars[slot].clone();
            v.parent = Some(slot);
            v.binding = None;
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
                        if let Some(data) = variant.and_then(|a| a.fields.get(field)) { label = names::member(tcx,data); }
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
                Projection::Deref if v.static_def.is_some() && v.key.projection.is_empty() => {
                    v.can_move_out = false;
                    v.writable = tcx.is_mutable_static(v.static_def.unwrap());
                    Part::Deref
                }
                Projection::Deref => {
                    if let Some(how) = v.ty.reference {
                        v.writable = how == How::Mutable && v.behind_ref != Some(How::Shared);
                        v.behind_ref = Some(if v.writable { How::Mutable } else { How::Shared });
                        if !(v.storage == Storage::Capture && v.captured.is_none()) {
                            v.behind_source_ref = true;
                        }
                    }
                    v.can_move_out &= v.ty.is_box;
                    v.name.text=self.vars[slot].dereferenced(&self.vars);
                    Part::Deref
                }
                Projection::Downcast(_, i) => {
                    if let ty::Adt(def, _) = *base_ty.ty.kind() {
                        if let Some(variant) = def.variants().get(i) {
                            v.name.text = format!("the value inside {}", names::definition(tcx,variant.def_id,variant.name));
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
                    if matches!(current_ty.kind(), ty::Array(..)) {
                        v.name.text = v.name.part_of().text;
                    } else {
                        v.can_move_out = false;
                        v.name.text = v.name.slice_of().text;
                    }
                    Part::Subslice { from, to, from_end }
                }
                Projection::OpaqueCast(t) => Part::OpaqueCast(format!("{:x}", tcx.type_id_hash(tcx.erase_and_anonymize_regions(t)))),
                Projection::UnwrapUnsafeBinder(t) => Part::UnwrapUnsafeBinder(format!("{:x}", tcx.type_id_hash(tcx.erase_and_anonymize_regions(t)))),
            };
            v.key.projection.push(part);
            if let Some(id)=v.static_def {
                // Reusing the same item in another statement creates
                // another MIR local. Keep every operand's original key.
                let head=*self.statics.entry((id,v.key.projection.clone())).or_insert(self.vars.len());
                v.written=(head!=self.vars.len()).then_some(head);
            }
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
                    v.behind_source_ref=target.behind_source_ref;
                }
            }
            v.name.place = Some(v.key.source());
            v.ty = ty;
            slot = self.add(current, v);
        }
        slot
    }
}
