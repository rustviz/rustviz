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
    pub pointee_sized: bool,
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
    pub(super) fn dereferenced(&self,vars:&[Variable],previous:bool)->String {
        if self.ty.is_box {return self.name.inside().text}
        let mut start=self;
        while start.capture.is_none() && start.written.is_none() &&
            start.key.projection.last()==Some(&Part::Deref) {
            let Some(base)=start.parent.map(|p|&vars[p]) else {break};
            if base.ty.reference.is_none() || base.static_address() {break;}
            start=base;
        }
        start.name.target(start.key!=self.key,previous).text
    }
    /// Slot zero is an output even when there is no caller.
    pub fn returns_to_caller(&self)->bool {
        self.storage==Storage::Return && self.parent.is_none()
    }

    pub fn incoming_static(&self)->bool {
        self.static_def.is_some() && self.root()!=0
    }

    /// The initializer writes the item itself. Uses in other
    /// bodies go through a scratch address and one dereference.
    pub fn static_address(&self)->bool {
        self.incoming_static() && self.parent.is_none()
    }

    /// A static use goes through the MIR pointer. Its first
    /// dereference is absent in the source, including on fields.
    pub fn static_path(&self)->Option<(DefId,&[Part])> {
        let def=self.static_def?;
        let path=self.key.projection.as_slice();
        Some((def,if self.incoming_static() {path.strip_prefix(&[Part::Deref])?} else {path}))
    }

    pub fn static_item(&self)->bool {
        matches!(self.static_path(),Some((_,[])))
    }

    /// Once another indirection is crossed, the storage belongs
    /// to the referent and the static's own rules stop applying.
    pub fn in_static(&self)->bool {
        self.static_path().is_some_and(|(_,path)|path.iter().all(|p| matches!(p,Part::Field(_))))
    }

    /// A struct or tuple field that can be named at the end of its
    /// binding, even when no expression in the body mentions it.
    pub fn named_field(&self)->bool {
        self.field && !self.temporary() && self.captured.is_none() && self.name.var.is_some()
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
    pub stored: dataflow::Stored<'tcx>,
    pub raw: Vec<Place<'tcx>>,
    pub vars: Vec<Variable>,
    pub slots: std::collections::HashMap<Place<'tcx>, Slot>,
    paths: BTreeMap<PlaceId, Slot>,
    /// Field count from the declaration, including fields never used.
    variants: BTreeMap<Slot,usize>,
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
    let pointee_copy = matches!(*t.kind(), ty::Ref(_, x, _) if copies(x));
    // Indexing through a reference selects the same element as indexing
    // its target. Copy of that element is independent of Copy of *r.
    let indexed_noncopy = match *t.peel_refs().kind() {
        ty::Array(x, _) | ty::Slice(x) => !copies(x),
        ty::Adt(def, args) if tcx.is_diagnostic_item(rustc_span::sym::Vec, def.did()) =>
            !copies(args.type_at(0)),
        _ => false,
    };
    let spelling = Spelling(tcx).spell(t);
    Type {
        pointee_sized: matches!(*t.kind(), ty::Ref(_,x,_) if traits && x.is_sized(tcx,env)),
        pointee_copy, indexed_noncopy, noun, reference, outer, has_destructor,nameable_parts,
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
        let mut p = Self { tcx, body, stored:dataflow::storage(tcx,body), raw: vec![], vars: vec![], slots: Default::default(), paths: Default::default(), variants: Default::default(), statics: Default::default(), types: Default::default() };
        let mut names = BTreeMap::new();
        let mut captures = Vec::new();
        for info in &body.var_debug_info {
            if let VarDebugInfoContents::Place(q) = info.value {
                if let Some(l) = q.as_local() { names.insert(l, info.name.to_string()); }
                else { captures.push((q,info.name.to_string())); }
            }
        }
        let def=body.source.def_id();
        let kind=tcx.def_kind(def);
        for (local, decl) in body.local_decls.iter_enumerated() {
            let initializes=local==mir::RETURN_PLACE &&
                matches!(kind,rustc_hir::def::DefKind::Static{nested:false,..});
            let span=if initializes {tcx.def_ident_span(def).unwrap_or(decl.source_info.span)}
                else {decl.source_info.span};
            let key = PlaceId::root(local);
            let ty = p.ty(decl.ty);
            let arg = local.index() > 0 && local.index() <= body.arg_count;
            let named=names.get(&local).filter(|_|decl.is_user_variable() || arg);
            let origin=syntax.declaration(local,decl,named,names_in_body);
            let (storage, label) = if initializes {
                (Storage::Static,tcx.item_name(def).to_string())
            } else if local==mir::RETURN_PLACE && kind.is_fn_like() {
                (Storage::Return, "the return value".to_string())
            } else if local==mir::RETURN_PLACE {
                // Const evaluation yields a value without storage on the
                // page. The written locals in the body still have uses.
                (Storage::Temporary, "the constant".into())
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
                static_def:match *decl.local_info() {
                    LocalInfo::StaticRef{def_id,..}=>Some(def_id),
                    _=>initializes.then_some(def),
                },
                row:origin.row,generated:origin.generated, parent: None, span,
                writable: if initializes {tcx.is_mutable_static(def)} else {decl.mutability.is_mut()},
                binding: matches!(storage, Storage::Binding | Storage::Argument).then(|| {
                    if decl.mutability.is_mut() {
                        Binding::Mutable { used: crate::checker::session::uses_mut(body, local) }
                    } else { Binding::Fixed }
                }),
                can_move_out: !initializes, behind_ref: None, behind_source_ref: false,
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
        syntax.headings(&mut p.vars,names_in_body,|group|dataflow::apart(body,&mut p.stored,group));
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
    /// A projected name depends on its parent, including the ordinal
    /// of an unnamed owner. The variant itself has its own spelling.
    fn projected_name(&self, v:&Variable, place:Place<'tcx>) -> String {
        let id=v.parent.unwrap();
        let parent=&self.vars[id];
        match v.key.projection.last().unwrap() {
            Part::Field(_) => {
                let label=v.label.rsplit('.').next().unwrap();
                if v.field {
                    if v.temporary() {return format!("field {label} of {}",parent.name.text);}
                    let home=&self.vars[v.captured.unwrap_or_else(||v.root())];
                    let suffix=v.label.strip_prefix(&home.label).expect("member path");
                    format!("{}{suffix}",home.name.text)
                } else if label=="0" && self.variants.get(&id)==Some(&1) {
                    parent.name.text.clone()
                } else {
                    format!("the field {label} of {}",parent.name.text)
                }
            }
            Part::Deref if !parent.static_address()=>parent.dereferenced(&self.vars,false),
            Part::Index(_)=>format!("an element of {}",parent.name.text),
            // Pattern positions carry a fixed offset. A suffix is
            // one-based from the end even for a dynamically sized slice.
            Part::ConstantIndex {offset,from_end,..}=>{
                // With a reference to a slice Rust spells the index
                // on the reference, omitting the dereference.
                let root=match (parent.key.projection.last(),parent.parent) {
                    (Some(Part::Deref),Some(b)) if self.vars[b].ty.reference.is_some()=>b,
                    _=>id,
                };
                let base=&self.vars[root];
                let direct=base.name.var.is_some() && (base.parent.is_none() || base.field || base.captured==Some(root));
                let owner=if direct {base} else {parent};
                owner.name.fixed_element(*offset,*from_end,direct).text
            }
            Part::Subslice{..}=>{
                if matches!(place.ty(self.body,self.tcx).ty.kind(),ty::Array(..)) { parent.name.part_of().text }
                else { parent.name.slice_of().text }
            }
            Part::Downcast(_)=>v.name.text.clone(),
            _=>parent.name.text.clone(),
        }
    }

    /// An unused sibling need not have a MIR operand. Could the same
    /// variant name refer to a different position of this product?
    fn sibling_variant(&self,owner:Slot,selection:Slot)->bool {
        let v=&self.vars[owner];
        let Some(parent)=v.parent else {return false};
        let tcx=self.tcx;
        let base=self.raw[parent].ty(self.body,tcx);
        let Some(Part::Field(index))=v.key.projection.last() else {
            return matches!(v.key.projection.last(),Some(Part::ConstantIndex {..})) &&
                !matches!(base.ty.kind(),ty::Array(_,len) if len.try_to_target_usize(tcx)==Some(1))
        };
        let picked=self.raw[selection].ty(self.body,tcx);
        let (ty::Adt(adt,_),Some(i))=(picked.ty.kind(),picked.variant_index) else {return false};
        let name=adt.variant(i).name;
        let matches=|other:Ty<'tcx>|matches!(other.kind(),ty::Adt(def,_) if def.is_enum() &&
            def.variants().iter().any(|variant|variant.name==name));
        match *base.ty.kind() {
            ty::Tuple(fields)=>fields.iter().enumerate().any(|(i,t)|i!=*index && matches(t)),
            ty::Adt(def,args)=>{
                let product=match base.variant_index {
                    Some(tag)=>def.variant(tag),
                    None if !def.is_enum()=>def.non_enum_variant(),
                    _=>return false,
                };
                product.fields.iter().enumerate().any(|(i,f)|i!=*index && matches(f.ty(tcx,args)))
            }
            _=>false,
        }
    }

    /// Names are body-local, in source order as for shadowing. A scratch
    /// operand without a lifetime of its own does not take a number.
    pub fn finish_names(&mut self, temporaries:&Temporaries) {
        let mut order:Vec<_>=temporaries.life.keys().filter_map(|&s|{
            let v=&self.vars[s];
            (v.parent.is_none() && v.temporary()).then_some((v.row,v.span.lo(),s))
        }).collect();
        order.sort_unstable();
        let mut counts=BTreeMap::new();
        let mut changed=BTreeSet::new();
        for (_,_,s) in order {
            let name=&mut self.vars[s].name.text;
            let n=counts.entry(name.clone()).or_insert(0);
            *n+=1;
            if *n>1 {
                *name=names::numbered_name(name,*n);
                changed.insert(s);
            }
        }

        // A variant identifies its payload only within one owner.
        // Each distinct downcast is interned once. An alias made for
        // a guard or a static names the same place as its written form.
        let mut variants=BTreeMap::new();
        for &s in self.variants.keys() {
            let v=&self.vars[s];
            if v.written.is_none() {
                *variants.entry(v.name.text.clone()).or_insert(0)+=1;
            }
        }
        if changed.is_empty() && variants.is_empty() {return}
        // Interning always puts a parent and a written place before
        // their dependents. Propagate through fields and indirections.
        for s in self.body.local_decls.len()..self.vars.len() {
            let v=&self.vars[s];
            let parent=v.parent.unwrap();
            let name=if let Some(alias)=v.written {
                if !changed.contains(&alias) {continue}
                self.vars[alias].name.text.clone()
            } else if self.variants.contains_key(&s) {
                if variants[&v.name.text]==1 && !self.sibling_variant(parent,s) {continue}
                v.name.within(&self.vars[parent].name).text
            } else if changed.contains(&parent) {
                self.projected_name(v,self.raw[s])
            } else {continue};
            self.vars[s].name.text=name;
            changed.insert(s);
        }
    }

    /// A move can split a product without splitting its drop glue.
    /// Collect only products above such a move. A sibling needing
    /// destruction need not occur in any operand or move path.
    pub fn drop_fields(&mut self,moved:impl Iterator<Item=Slot>)->BTreeMap<Slot,Vec<Slot>> {
        let mut parents=BTreeSet::new();
        for mut child in moved {
            if self.vars[child].ty.needs_drop {continue}
            while let Some(s)=self.vars[child].parent {
                if !matches!(self.vars[child].key.projection.last(),Some(Part::Field(_))) ||
                    !parents.insert(s) {break}
                child=s;
            }
        }
        let mut parts=BTreeMap::new();
        let tcx=self.tcx;
        for s in parents {
            let v=&self.vars[s];
            if !v.ty.needs_drop || v.ty.has_destructor {continue}
            let base=self.raw[s];
            let fields=match *base.ty(self.body,tcx).ty.kind() {
                ty::Tuple(ts)=>ts.iter().collect::<Vec<_>>(),
                ty::Adt(def,args) if def.is_struct()=>def.non_enum_variant().fields.iter()
                    .map(|f|f.ty(tcx,args)).collect(),
                _=>continue,
            };
            let mut live=vec![];
            for (i,ty) in fields.into_iter().enumerate() {
                if !self.ty(ty).needs_drop {continue}
                let field=Projection::Field(rustc_abi::FieldIdx::from_usize(i),ty);
                live.push(self.intern(base.project_deeper(&[field],tcx)));
            }
            if !live.is_empty() {parts.insert(s,live);}
        }
        parts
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
            let mut arity=None;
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
                    Part::Field(field.index())
                }
                Projection::Deref if self.vars[slot].static_address() => {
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
                    Part::Deref
                }
                Projection::Downcast(_, i) => {
                    if let ty::Adt(def, _) = *base_ty.ty.kind() {
                        if let Some(variant) = def.variants().get(i) {
                            arity=Some(variant.fields.len());
                            v.name.text = Name::from(names::definition(tcx,variant.def_id,variant.name)).inside().text;
                        }
                    }
                    Part::Downcast(i.index())
                }
                Projection::Index(index) => {
                    v.can_move_out = false;
                    Part::Index(index.index())
                }
                Projection::ConstantIndex { offset, min_length, from_end } => {
                    if !matches!(base_ty.ty.kind(), ty::Array(..)) { v.can_move_out = false; }
                    Part::ConstantIndex { offset, min_length, from_end }
                }
                Projection::Subslice { from, to, from_end } => {
                    if !matches!(current_ty.kind(), ty::Array(..)) { v.can_move_out = false; }
                    Part::Subslice { from, to, from_end }
                }
                Projection::OpaqueCast(t) => Part::OpaqueCast(format!("{:x}", tcx.type_id_hash(tcx.erase_and_anonymize_regions(t)))),
                Projection::UnwrapUnsafeBinder(t) => Part::UnwrapUnsafeBinder(format!("{:x}", tcx.type_id_hash(tcx.erase_and_anonymize_regions(t)))),
            };
            v.key.projection.push(part);
            v.name.text=self.projected_name(&v,current);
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
            if let Some(n)=arity {self.variants.insert(slot,n);}
        }
        slot
    }
}
