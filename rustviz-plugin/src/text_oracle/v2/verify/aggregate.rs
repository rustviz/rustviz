//! Prove which component receives a value. Walk forward only through
//! single-definition temporaries, stopping at the first real operand.
//! Product positions are MIR aggregate slots, including named fields.
use super::*;

impl Component {
    pub(super) fn project(&self, id: &mut PlaceId, name: &mut String) {
        use crate::facts::EndProjection as E;
        if name.starts_with('*') && !name.contains(' ') {
            *name = format!("({name})");
        }
        let field = match self {
            Self::Array { index, length } => {
                id.projection.push(E::ConstantIndex {
                    offset: *index as u64,
                    min_length: *length as u64,
                    from_end: false,
                });
                if name.contains(' ') {
                    *name = format!("element {index} of {name}")
                } else {
                    name.push_str(&format!("[{index}]"))
                }
                return;
            }
            Self::Variant {
                variant,
                index,
                field,
                variant_name,
                option_string,
                arity,
            } => {
                id.projection
                    .extend([E::Downcast(*variant), E::Field(*index)]);
                *name = if *option_string && !name.ends_with(']') {
                    format!("the String in {name}")
                }else if *arity == 1 {
                    format!("the {variant_name} payload of {name}")
                } else {
                    variant_label(field,variant_name,name)
                };
                return;
            }
            Self::Field { index, field, .. } => {
                id.projection.push(E::Field(*index));
                field.clone()
            }
            Self::Tuple(index) => {
                id.projection.push(E::Field(*index));
                index.to_string()
            }
        };
        if name.contains(' ') {
            *name = component_label(field,name)
        } else {
            name.push('.');
            name.push_str(&field)
        }
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn component(
        &self,
        kind: &AggregateKind<'tcx>,
        i: usize,
        n: usize,
    ) -> Option<Component> {
        if i >= n {
            return None;
        }
        Some(match kind {
            AggregateKind::Array(_) => Component::Array {
                index: i,
                length: n,
            },
            AggregateKind::Tuple => Component::Tuple(i),
            AggregateKind::Adt(id, v, args, .., None) => {
                let adt = self.tcx.adt_def(*id);
                let variant = adt.variant(*v);
                if variant.fields.len() != n || adt.is_union() {
                    return None;
                }
                let field = variant
                    .fields
                    .get(rustc_abi::FieldIdx::from_usize(i))?
                    .name
                    .to_string();
                if adt.is_enum() {
                    Component::Variant {
                        variant: v.index(),
                        index: i,
                        field,
                        variant_name: variant.name.to_string(),
                        option_string:n==1 && self.tcx.lang_items().option_type()==Some(*id) &&
                            args.type_at(0).ty_adt_def().is_some_and(|d|
                                self.tcx.is_lang_item(d.did(),rustc_hir::LangItem::String)),
                        arity: n,
                    }
                } else {
                    Component::Field {
                        index: i,
                        field,
                        adt: variant.name.to_string(),
                    }
                }
            }
            _ => return None,
        })
    }

    pub(super) fn receiving_place(&self, p: Place<'tcx>) -> Option<Named> {
        if p.as_local() == Some(RETURN_PLACE) {
            if let Some((item, ..)) = self.static_destination() {
                return Some(item);
            }
            return Some(Named {
                id: PlaceId::local(RETURN_PLACE),
                name: "the return value".into(),
                ty: self.category(p.ty(self.mir, self.tcx).ty),
                components: vec![],
            });
        }
        self.named(p)
    }

    // An aggregate can in turn be an operand of another aggregate.
    // Require the drawn endpoint to be the root or the exact component.
    pub(super) fn assembled(
        &self,
        to: &Target,
        p: Place<'tcx>,
        parts: &[Component],
        leaf: Category,
    ) -> Option<Destination> {
        if parts.is_empty() && *to == Target::Return && p.as_local() == Some(RETURN_PLACE) {
            return Some(Destination::Return);
        }
        let mut dest = self.receiving_place(p)?;
        if !parts.is_empty() && !dest.id.projection.is_empty() {
            return None;
        }
        for part in parts {
            part.project(&mut dest.id, &mut dest.name)
        }
        if !self.place_matches(to, p) && !matches!(to,Target::Place(id) if *id==dest.id) {
            return None;
        }
        dest.ty = leaf;
        dest.components = parts.to_vec();
        Some(Destination::Place(dest))
    }

    pub(super) fn deliver(
        &self,
        route: &mut Vec<Location>,
        mut temp: Place<'tcx>,
        to: &Target,
        mut parts: Vec<Component>,
        leaf: Category,
    ) -> Option<Destination> {
        for _ in 0..16 {
            if let Some(d) = self.assembled(to, temp, &parts, leaf) {
                return Some(d);
            }
            // A call result has its own receipt proof with its
            // normal successor and exact component (receipts.rs).
            if !parts.is_empty() && self.place_matches(to,temp)
                && matches!(self.assignment(*route.first()?),Some((_,Rvalue::Use(_)|Rvalue::Aggregate(..)))) {
                if let Some(mut owner) = self.literal_product(*route.last()?, temp) {
                    for part in &parts {
                        part.project(&mut owner.id,&mut owner.name);
                    }
                    owner.ty=leaf;
                    owner.components=parts;
                    return Some(Destination::Place(owner));
                }
            }
            let at = self.consumer(*route.last()?, temp)?;
            if route.contains(&at) {
                return None;
            }
            route.push(at);
            if let Some(TerminatorKind::Call { func, args, .. }) = self.term(at) {
                if *to != Target::Call(at) || !parts.is_empty() {
                    return None;
                }
                let i = args.iter().position(|a| a.node.place() == Some(temp))?;
                return self.call_input(at, func, i);
            }
            let (dest, rv) = self.assignment(at)?;
            match rv {
                Rvalue::Use(op) if op.place() == Some(temp) => {}
                Rvalue::Aggregate(kind, ops) => {
                    let i = ops.iter().position(|op| op.place() == Some(temp))?;
                    if matches!(&**kind, AggregateKind::Closure(..)) {
                        if !parts.is_empty() {
                            return None;
                        }
                        return self.capture_destination(route, *dest, kind, i, to);
                    }
                    parts.insert(0, self.component(kind, i, ops.len())?);
                }
                _ => return None,
            }
            temp = *dest;
        }
        None
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A single aggregate write can initialize several distinct field
    // columns. Match the exact product projection and input position.
    // Describe the state change here, leaving direction to the arrow.
    pub(super) fn member_store(
        &self,
        at: Location,
        p: &PlaceId,
        root: Place<'tcx>,
        rv: &Rvalue<'tcx>,
    ) -> Option<Fact> {
        let [crate::facts::EndProjection::Field(i)] = &p.projection[..] else {
            return None;
        };
        if root.as_local() != Some(p.local) {
            return None;
        }
        let Rvalue::Aggregate(kind, ops) = rv else {
            return None;
        };
        let part = self.component(kind, *i, ops.len())?;
        if !matches!(part, Component::Field { .. } | Component::Tuple(_)) {
            return None;
        }
        let input = ops.iter().nth(*i)?;
        let ty = self
            .tcx
            .erase_and_anonymize_regions(input.ty(self.mir, self.tcx));
        let Destination::Place(dest) =
            self.assembled(&Target::Place(p.clone()), root, &[part], self.category(ty))?
        else {
            return None;
        };
        if dest.id != *p {
            return None;
        }
        let string = ty
            .ty_adt_def()
            .is_some_and(|d| self.tcx.is_lang_item(d.did(), rustc_hir::LangItem::String));
        let copy_type = self
            .tcx
            .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty);
        let constant = copy_type && self.primitive_constant(input);
        let copied_from = if copy_type {
            self.member_copy(input, at)
        } else {
            None
        };
        let origin = Some(StoreOrigin::Member {
            operand: *i,
            string,
            copy_type,
            copied_from,
            constant,
        });
        Some(Fact::Store {
            stored: None,
            dest,
            origin,
            iterator: false,
        })
    }

    // Being Copy only describes the type. A field can receive a fresh
    // Some(30), a call result or a literal of that type. Trace the exact
    // operand through plain temporary forwarding to an actual read.
    fn member_copy(&self, input: &Operand<'tcx>, at: Location) -> Option<Named> {
        let mut op = input;
        let mut cut = at;
        let mut seen = BTreeSet::new();
        loop {
            let place = op.place()?;
            if let Some(src) = self.named(place) {
                return matches!(op, Operand::Copy(_)).then_some(src);
            }
            if !seen.insert(place.as_local()?) {
                return None;
            }
            cut = self.prior(place, cut)?;
            let (dest, Rvalue::Use(value)) = self.assignment(cut)? else {
                return None;
            };
            if *dest != place {
                return None;
            }
            op = value;
        }
    }

    // Describe construction, never evaluate a constant. MIR can
    // contain a constant of a non-Copy type. Limit this to primitive
    // values, excluding references, pointers and all promotions.
    pub(super) fn primitive_constant(&self, op: &Operand<'tcx>) -> bool {
        matches!(op, Operand::Constant(_))
            && matches!(
                op.ty(self.mir, self.tcx).kind(),
                ty::Bool | ty::Int(_) | ty::Uint(_) | ty::Char | ty::Float(_)
            )
    }

    pub(super) fn string_origin(&self, ty: Ty<'tcx>) -> Option<StoreOrigin> {
        self.tcx
            .is_lang_item(ty.ty_adt_def()?.did(), rustc_hir::LangItem::String)
            .then_some(StoreOrigin::OwnedString)
    }

    // A call into an ordinary binding still has a statically known
    // destination type even if the constructor is in a different body.
    // Include nested generic arguments in the lifetime test. No
    // conclusion about pointer provenance follows from this fact.
    pub(super) fn returned_adt(&self, at: Location) -> Option<StoreOrigin> {
        use rustc_middle::ty::TypeVisitableExt;
        let TerminatorKind::Call {
            destination,
            target: Some(success),
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let local = destination.as_local()?;
        let decl = &self.mir.local_decls[local];
        if !decl.is_user_variable()
            || self.iterators.contains(&local)
            || decl.ty.has_param()
            || decl.ty.has_aliases()
        {
            return None;
        }
        let ty::Adt(def, _) = decl.ty.kind() else {
            return None;
        };
        if !def.is_enum() && !def.is_struct() {
            return None;
        }
        let type_name = self.tcx.opt_item_name(def.did())?.to_string();
        let copy = self.tcx.type_is_copy_modulo_regions(
            self.mir.typing_env(self.tcx),
            self.tcx.erase_and_anonymize_regions(decl.ty),
        );
        let no_lifetimes = !decl.ty.walk().any(|a| a.as_region().is_some());
        // A concrete Rc/Arc has no built-in mutable dereference.
        // Ask rustc for every possibly matching impl, blanket impls
        // included. Even an ambiguous candidate blocks the negative.
        let no_deref_mut = if self.tcx.is_diagnostic_item(rustc_span::sym::Rc, def.did())
            || self.tcx.is_diagnostic_item(rustc_span::sym::Arc, def.did())
        {
            self.tcx.lang_items().deref_mut_trait().is_some_and(|tr| {
                let mut candidate = false;
                self.tcx.for_each_relevant_impl(
                    tr,
                    self.tcx.erase_and_anonymize_regions(decl.ty),
                    |_| candidate = true,
                );
                !candidate
            })
        } else {
            false
        };
        Some(StoreOrigin::ReturnedAdt {
            type_name,
            copy,
            no_lifetimes,
            no_deref_mut,
            normal: success.start_location(),
        })
    }
    pub(super) fn construction(&self, rv: &Rvalue<'tcx>) -> Option<StoreOrigin> {
        let Rvalue::Aggregate(kind, ops) = rv else {
            if matches!(rv,Rvalue::Use(op) if self.primitive_constant(op)) {
                return Some(StoreOrigin::Scalar);
            }
            return self.string_origin(rv.ty(self.mir, self.tcx));
        };
        if matches!(**kind, AggregateKind::Closure(..)) {
            return Some(StoreOrigin::Closure);
        }
        let arity = ops.len();
        let form = match self.component(kind, 0, arity)? {
            Component::Tuple(_) => Construction::Tuple,
            Component::Array { .. } => Construction::Array,
            Component::Field { adt, .. } => Construction::Struct(adt),
            Component::Variant {
                variant,
                variant_name,
                ..
            } => Construction::Variant {
                index: variant,
                name: variant_name,
            },
        };
        // Tuple and struct members can have their own field dots.
        // On an array or variant only use the collective claim if
        // every slot is supplied by a primitive constant operand.
        let constants = matches!(form, Construction::Array | Construction::Variant { .. })
            && ops.iter().all(|op| self.primitive_constant(op));
        // Only report a negative Copy query for a concrete, non-generic
        // record. An abstract T without a Copy bound could still be Copy.
        let ty = self.tcx.erase_and_anonymize_regions(rv.ty(self.mir, self.tcx));
        let record_copy = match ty.kind() {
            ty::Adt(def, args)
                if def.is_struct()
                    && args.is_empty()
                    && matches!(form, Construction::Struct(_)) =>
            {
                Some(
                    self.tcx
                        .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty),
                )
            }
            _ => None,
        };
        Some(StoreOrigin::Aggregate {
            record_copy,
            expanded: None,
            form,
            arity,
            constants,
        })
    }

    // Returning a value directly into a place is different from
    // transferring it out of a staging slot. Require both the actual
    // operand and the type check before calling the latter a move.
    pub(super) fn result_movement(
        &self,
        route: &[Location],
        tmp: Place<'tcx>,
    ) -> Option<ResultPath> {
        let &[call, at] = route else { return None };
        if self.consumer(call, tmp) != Some(at) {
            return None;
        }
        let (_, rv) = self.assignment(at)?;
        let (operand, op) = match rv {
            Rvalue::Use(op) if op.place() == Some(tmp) => (0, op),
            Rvalue::Aggregate(_, ops) => ops
                .iter()
                .enumerate()
                .find(|(_, op)| op.place() == Some(tmp))?,
            _ => return None,
        };
        let ty = self
            .tcx
            .erase_and_anonymize_regions(op.ty(self.mir, self.tcx));
        let copy = self
            .tcx
            .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty);
        if !matches!(
            (op, copy),
            (Operand::Copy(_), true) | (Operand::Move(_), false)
        ) {
            return None;
        }
        // In a field replacement both the target place and the
        // receiving component identify the projected field. Keep
        // its type and field name separately from a product build.
        let field = match self.assignment(at)? {
            (place, Rvalue::Use(_))
                if let [ProjectionElem::Field(f, _)] = &place.projection[..] =>
            {
                match self.mir.local_decls[place.local].ty.kind() {
                    ty::Adt(adt, _) if adt.is_struct() => {
                        let v = adt.non_enum_variant();
                        Some(Component::Field {
                            index: f.index(),
                            field: v.fields[*f].name.to_string(),
                            adt: v.name.to_string(),
                        })
                    }
                    ty::Tuple(_) => Some(Component::Tuple(f.index())),
                    _ => None,
                }
            }
            _ => None,
        };
        Some(ResultPath::Staged {
            field,
            source: PlaceId::new(self.tcx, tmp),
            operand,
            copy,
            assignment: None,
        })
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn constant_static(&self, source:&PlaceId, address:Location) -> Option<u32>{
        let LocalInfo::StaticRef{def_id,is_thread_local:false}=*self.mir.local_decls[source.local].local_info()
            else{return None};
        let (slot,Rvalue::Use(Operand::Constant(c)))=self.assignment(address)? else{return None};
        if slot.as_local()!=Some(source.local) || c.check_static_ptr(self.tcx)!=Some(def_id) ||
            self.tcx.is_mutable_static(def_id) {return None}
        let item=def_id.as_local()?;
        if !self.tcx.hir_body_owners().any(|d| d==item) {return None}
        let init=&crate::portable::get_body_with_borrowck_facts(self.tcx,item).body;
        let ty=init.local_decls[RETURN_PLACE].ty;
        if init.basic_blocks.len()!=1{return None}
        let block=&init[START_BLOCK];
        let [stmt]=block.statements.as_slice() else{return None};
        if !matches!(block.terminator().kind,TerminatorKind::Return) ||
            !matches!(*ty.kind(),ty::Ref(_,_,m) if !m.is_mut()) ||
            !matches!(&stmt.kind,StatementKind::Assign(a) if a.0.as_local()==Some(RETURN_PLACE) &&
                matches!(a.1,Rvalue::Use(Operand::Constant(_)))) {return None}
        Some(item.local_def_index.as_u32())
    }
    // A const operand has no source place. A static read really
    // does copy from a place. Require both rustc's static reference
    // local and the same allocation at the making of that reference.
    pub(super) fn item_read(&self, at: Location, rv: &Rvalue<'tcx>) -> Option<StoreOrigin> {
        use rustc_hir::def::DefKind;
        // Literal slices are often staged as an anonymous &'_ str,
        // then immediately reborrowed for the binding. The bytes must
        // come from the very definition behind this dereference.
        let op = match rv {
            Rvalue::Use(op) => op,
            Rvalue::Ref(_, BorrowKind::Shared, p)
                if matches!(&p.projection[..], [ProjectionElem::Deref]) =>
            {
                let prev = Location {
                    block: at.block,
                    statement_index: at.statement_index.checked_sub(1)?,
                };
                let (tmp, Rvalue::Use(op @ Operand::Constant(..))) = self.assignment(prev)? else {
                    return None;
                };
                if tmp.as_local() != Some(p.local)
                    || self.mir.local_decls[p.local].is_user_variable()
                    || !matches!(tmp.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,t,m) if !m.is_mut() && matches!(t.kind(),ty::Str))
                {
                    return None;
                }
                op
            }
            _ => return None,
        };
        let item = |id: rustc_hir::def_id::DefId| {
            let name = self.tcx.opt_item_name(id)?.to_string();
            (id.is_local() && self.tcx.def_path_str(id) == name).then_some(name)
        };
        match op {
            Operand::Constant(c) if matches!(c.const_.ty().kind(),ty::Ref(_,t,m) if !m.is_mut() && matches!(t.kind(),ty::Str)) =>
            {
                // Require actual constant bytes, not just a &'_ str type.
                let bytes = match c.const_ {
                    Const::Val(value, _) => value.try_get_slice_bytes_for_diagnostics(self.tcx)?,
                    Const::Ty(_, value) => value.try_to_value()?.try_to_raw_bytes(self.tcx)?,
                    _ => return None,
                };
                std::str::from_utf8(bytes).ok()?;
                use rustc_lexer::{FrontmatterAllowed,LiteralKind,TokenKind,tokenize};
                let literal=!c.span.is_dummy() && !c.span.from_expansion() &&
                    self.tcx.sess.source_map().span_to_snippet(c.span).is_ok_and(|text|{
                        let mut tokens=tokenize(&text,FrontmatterAllowed::No);
                        matches!(tokens.next().map(|t|t.kind),
                            Some(TokenKind::Literal{kind:LiteralKind::Str{terminated:true}|LiteralKind::RawStr{n_hashes:Some(_)}, suffix_start}) if suffix_start as usize==text.len())
                            && tokens.next().is_none()
                    });
                Some(if literal {StoreOrigin::StaticStr}else{StoreOrigin::ConstantStr})
            }
            Operand::Constant(c) if self.primitive_constant(op) => {
                let Const::Unevaluated(u, _) = c.const_ else {
                    return None;
                };
                if u.promoted.is_some()
                    || !matches!(self.tcx.def_kind(u.def), DefKind::Const { .. })
                {
                    return None;
                }
                Some(StoreOrigin::NamedConstant { item: item(u.def)? })
            }
            Operand::Copy(p) if matches!(&p.projection[..], [ProjectionElem::Deref]) => {
                let LocalInfo::StaticRef {
                    def_id,
                    is_thread_local: false,
                } = *self.mir.local_decls[p.local].local_info()
                else {
                    return None;
                };
                let address = Location {
                    block: at.block,
                    statement_index: at.statement_index.checked_sub(1)?,
                };
                let (d, Rvalue::Use(Operand::Constant(c))) = self.assignment(address)? else {
                    return None;
                };
                if d.as_local() != Some(p.local)
                    || c.check_static_ptr(self.tcx) != Some(def_id)
                    || !self.tcx.type_is_copy_modulo_regions(
                        self.mir.typing_env(self.tcx),
                        self.tcx.erase_and_anonymize_regions(p.ty(self.mir, self.tcx).ty),
                    )
                {
                    return None;
                }
                Some(StoreOrigin::StaticRead {
                    item: item(def_id)?,
                    source: PlaceId::new(self.tcx, *p),
                    address,
                })
            }
            _ => None,
        }
    }
}

impl<'tcx> Compiler<'_, 'tcx>{
    pub(super) fn value_label(&self,p:Place<'tcx>)->Option<String>{
        let t=p.ty(self.mir,self.tcx).ty;
        Some(match t.kind(){
            ty::Bool|ty::Char|ty::Int(_)|ty::Uint(_)|ty::Float(_)=>t.to_string(),
            ty::Adt(def,_)=>self.tcx.item_name(def.did()).to_string(),
            ty::Closure(..)=>"closure".into(),
            ty::Array(..)=>"array".into(),
            ty::Tuple(fields) if fields.is_empty()=>"unit value".into(),
            ty::Tuple(_)=>"tuple".into(),
            ty::RawPtr(..)=>"raw pointer".into(),
            ty::FnPtr(..)=>"function pointer".into(),
            ty::FnDef(def,_)=>format!("function item {}",self.tcx.item_name(*def)),
            ty::Coroutine(def,_) if matches!(self.tcx.coroutine_kind(*def),
                Some(rustc_hir::CoroutineKind::Desugared(rustc_hir::CoroutineDesugaring::Async,_)))=>"future".into(),
            ty::Alias(ty::AliasTy{kind:ty::Opaque{def_id},args,..})=>{
                let lang=self.tcx.lang_items();
                // Only the declared trait and exact self type matter.
                // Reject a bound if either would require normalization.
                let bounds=self.tcx.item_bounds(*def_id).instantiate(self.tcx,args).skip_normalization();
                let mut out=None;
                for bound in bounds.iter(){
                    let Some(tr)=bound.as_trait_clause() else{continue};
                    let tr=tr.skip_binder();
                    if tr.self_ty()!=t || tr.polarity!=ty::PredicatePolarity::Positive{continue}
                    let id=Some(tr.def_id());
                    if id==lang.future_trait(){out=Some("future");break}
                    if [lang.fn_trait(),lang.fn_mut_trait(),lang.fn_once_trait()].contains(&id){
                        out=Some("callable value");
                    }
                }
                out?.into()
            },
            ty::Param(p)=>format!("value of type {}",p.name),
            _=>return None,
        })
    }
}

impl Compiler<'_, '_> {
    // For a named reference initialized directly from a static, peel
    // only shared reborrows of a unique scratch pointer. A projected
    // field, a reference copied out of the static and a promoted
    // constant all have different meanings.
    pub(super) fn static_reference(&self,p:&Proven)->Option<(String,Vec<String>)>{
        let Fact::Store{dest,origin:None,..}=&p.fact else{return None};
        let MarkWitness::Point(Cut::At(mut at))=p.domain.witness else{return None};
        if !dest.id.projection.is_empty() || !self.names.contains_key(&dest.id.local){return None}
        let mut slot=dest.id.local;
        let mut path=vec![];
        let mut seen=BTreeSet::new();
        while seen.insert(at){
            let (output,value)=self.assignment(at)?;
            if output.as_local()!=Some(slot){return None}
            path.push(format!("{at:?}"));
            match value{
                Rvalue::Ref(_,BorrowKind::Shared,place) if place.projection[..]==[ProjectionElem::Deref]=>{
                    slot=place.local;
                    if slot.index()<=self.mir.arg_count || self.names.contains_key(&slot) ||
                        self.mir.local_decls[slot].is_user_variable(){return None}
                    at=self.prior(Place::from(slot),at)?;
                }
                Rvalue::Use(Operand::Constant(c)) if path.len()>1=>{
                    let LocalInfo::StaticRef{def_id,is_thread_local:false}=*self.mir.local_decls[slot].local_info()
                        else{return None};
                    if !def_id.is_local() || self.tcx.is_mutable_static(def_id) ||
                        c.check_static_ptr(self.tcx)!=Some(def_id){return None}
                    path.reverse();
                    return Some((self.tcx.def_path_str(def_id),path))
                }
                _=>return None,
            }
        }
        None
    }
}


#[derive(Debug)]
pub(in super::super) struct StrokeValue {
    pub label: String,
    pub owns: bool,
}

impl<'tcx> Compiler<'_, 'tcx> {
    /// Only enrich the value-only stroke. Its place may be a projection,
    /// so looking up the root local's type would name the wrong value.
    pub(super) fn stroke_value(&self, fact: &Fact) -> Option<StrokeValue> {
        let Fact::Access {
            place,
            access: Access::Read | Access::Initialized | Access::SharedDuring,
            owned_type: None, ..
        } = fact else { return None };
        if place.ty != Category::Value {
            return None;
        }
        let q = state::State::product_place(self, &place.id)?;
        let t = q.ty(self.mir, self.tcx).ty;
        let leaf = |t: Ty<'tcx>| match t.kind() {
            ty::Bool | ty::Char | ty::Int(_) | ty::Uint(_) | ty::Float(_) => Some(t.to_string()),
            ty::Adt(def, args) if !def.is_union() && args.is_empty() =>
                Some(self.tcx.item_name(def.did()).to_string()),
            _ => None,
        };
        let label = match t.kind() {
            ty::Tuple(parts) if (2..=4).contains(&parts.len()) => {
                let parts = parts.iter().map(leaf).collect::<Option<Vec<_>>>()?;
                format!("({})", parts.join(", "))
            }
            ty::Array(elem, len) =>
                format!("[{}; {}]", leaf(*elem)?, len.try_to_target_usize(self.tcx)?),
            ty::Closure(..) => return Some(StrokeValue { label: self.value_label(q)?, owns: false }),
            ty::Param(p) if !p.name.as_str().contains(char::is_whitespace) =>
                return Some(StrokeValue { label: self.value_label(q)?, owns: false }),
            _ => leaf(t)?,
        };
        Some(StrokeValue {
            label,
            owns: t.needs_drop(self.tcx, self.mir.typing_env(self.tcx)),
        })
    }
}
