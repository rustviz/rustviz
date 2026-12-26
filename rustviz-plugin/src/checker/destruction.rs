//! Match destruction in post-elaboration MIR to its original point. Spans
//! alone are not unique: several exits can use the same brace, and one
//! destructor can become a ladder of field drops. A new child source scope
//! travels through the lowering with the terminator it labels.
use super::*;
mod paths;
use mir::{BasicBlock, TerminatorKind as Term};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Frequency { #[default] Never, Sometimes, Always }

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Destruction {
    pub place: Slot,
    pub replaced: bool,
    pub frequency: Frequency,
    pub parts: BTreeMap<Slot,PartDrop>,
    /// Post-elaboration blocks, for comparison with rustc's MIR.
    pub blocks: Vec<usize>,
    /// The explicit call on the owner, distinct from drop glue for
    /// its contents. Each has an independent set of flags.
    pub destructors: BTreeMap<Slot,PartDrop>,
    pub unmapped: Vec<usize>,
}

/// A field can have a different drop flag from its siblings.
#[derive(Default,Debug,Clone,Serialize)]
pub(crate) struct PartDrop {
    pub frequency: Frequency,
    pub blocks: Vec<usize>,
}

/// Drop elaboration precedes StateTransform. Its drop flags and futures
/// can be live across suspension even though no such local was borrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum SavedOrigin { Local, DropFlag, DropFuture, Unknown }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Suspension { Yield, AsyncDrop, Unknown }

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Saved {
    pub origin: SavedOrigin,
    pub suspension: Suspension,
    pub variant: usize,
    pub field: usize,
    pub at: Option<Point>,
    pub row: usize,
    /// A post-analysis temporary may have no pre-lowering local.
    pub place: Option<Slot>,
    pub name: Option<String>,
}

/// An elaborated drop can address a part of the original place through
/// a fresh pointer. Follow only definitions of fresh locals which uniquely
/// dominate their use. The borrow-checker's original locals end the walk.
struct Lowering<'a,'tcx> {
    tcx: TyCtxt<'tcx>,
    original: &'a Body<'tcx>,
    body: &'a Body<'tcx>,
    defs: BTreeMap<Local,Option<Location>>,
    sources: &'a BTreeMap<usize,usize>,
}

impl<'a,'tcx> Lowering<'a,'tcx> {
    fn new(tcx:TyCtxt<'tcx>,original:&'a Body<'tcx>,body:&'a Body<'tcx>,sources:&'a BTreeMap<usize,usize>) -> Self {
        let mut defs=BTreeMap::new();
        for (block,data) in mir::traversal::preorder(body) {
            for (statement_index,stmt) in data.statements.iter().enumerate() {
                let mir::StatementKind::Assign(pair)=&stmt.kind else {continue};
                let Some(l)=pair.0.as_local() else {continue};
                if l.index()>=original.local_decls.len() {
                    defs.entry(l).and_modify(|d|*d=None).or_insert(Some(Location{block,statement_index}));
                }
            }
        }
        Self {tcx,original,body,defs,sources}
    }

    /// StateTransform replaces saved locals with variant fields and
    /// captured variables with fields of the environment passed by Pin.
    fn in_frame(&self,q:Place<'tcx>) -> Option<Place<'tcx>> {
        use mir::ProjectionElem as P;
        let [P::Deref,tail @ ..]=&q.projection[..] else {return None};
        let ty=self.body.local_decls[q.local].ty.builtin_deref(true)?;
        if !matches!(*ty.kind(),ty::Coroutine(id,_) if id==self.original.source.def_id()) {return None;}
        let (local,projection)=match tail {
            [P::Downcast(_,v),P::Field(i,_),tail @ ..] => {
                let layout=self.body.coroutine_layout_raw()?;
                let field=*layout.variant_fields.get(*v)?.get(*i)?;
                let scope=layout.field_tys[field].source_info.scope;
                (*self.sources.get(&scope.index())?,tail)
            }
            [P::Field(..),..] => (1,tail),
            _ => return None,
        };
        Some(Place::from(Local::from_usize(local)).project_deeper(projection,self.tcx))
    }

    // Lowering reveals opaque return types, including the future
    // produced by an async call, and erases region variables.
    fn same_type(&self,original:Ty<'tcx>,lowered:Ty<'tcx>) -> bool {
        let expected=self.tcx.erase_and_anonymize_regions(lowered);
        self.tcx.erase_and_anonymize_regions(original)==expected ||
        self.tcx.try_normalize_erasing_regions(self.body.typing_env(self.tcx),ty::Unnormalized::new(original))
            .is_ok_and(|normal|normal==expected)
    }

    fn original(&self,mut q:Place<'tcx>,mut at:Location) -> Option<Place<'tcx>> {
        use mir::{Operand as O,ProjectionElem as P,Rvalue as R};
        let tcx=self.tcx;
        let ty=q.ty(self.body,tcx).ty;
        loop {
            if let Some(p)=self.in_frame(q) {q=p;break;}
            if q.local.index()<self.original.local_decls.len() {
                if !self.same_type(self.original.local_decls[q.local].ty,self.body.local_decls[q.local].ty) {return None;}
                break;
            }
            let from=(*self.defs.get(&q.local)?)?;
            if from.block==at.block {
                if from.statement_index>=at.statement_index {return None;}
            } else if !self.body.basic_blocks.dominators().dominates(from.block,at.block) {return None;}
            let stmt=&self.body[from.block].statements[from.statement_index];
            let mir::StatementKind::Assign(pair)=&stmt.kind else {return None};
            let tail=&q.projection[..];
            q=match pair.1 {
                R::Ref(_,_,p) if matches!(tail.first(),Some(P::Deref)) => p.project_deeper(&tail[1..],tcx),
                R::Use(O::Copy(p)|O::Move(p)) => p.project_deeper(tail,tcx),
                // Deref of Box<T> becomes a pointer projected from
                // the Box's representation. Keep the rest of the
                // projection, e.g. (*p).second after (*p).first moved.
                R::Cast(mir::CastKind::Transmute,O::Copy(p),dest) if matches!(tail.first(),Some(P::Deref)) => {
                    let [path @ ..,P::Field(a,_),P::Field(b,_)]=&p.projection[..] else {return None};
                    if a.index()!=0 || b.index()!=0 {return None;}
                    let owner=Place{local:p.local,projection:tcx.mk_place_elems(path)};
                    let inner=owner.ty(self.body,tcx).ty.boxed_ty()?;
                    if dest!=Ty::new_imm_ptr(tcx,inner) {return None;}
                    owner.project_deeper(tail,tcx)
                }
                _=>return None,
            };
            at=from;
        }
        self.same_type(q.ty(self.original,tcx).ty,ty).then_some(q)
    }
}

pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, g: &Graph,
                         p: &mut Places<'tcx>) -> (BTreeMap<Point, Destruction>, Vec<Saved>) {
    let mut result = BTreeMap::new();
    for (n, node) in g.nodes.iter().enumerate() {
        if node.at == b.terminator_loc(node.at.block) {
            if let Term::Drop { place, replace, .. } = b[node.at.block].terminator().kind {
                result.insert(n, Destruction { place: p.intern(place), replaced: replace,
                    destructors:BTreeMap::new(), unmapped:vec![], frequency: Frequency::Never, parts: BTreeMap::new(), blocks: vec![] });
            }
        }
    }
    let mut saved = Vec::new();
    if result.is_empty() && b.coroutine.is_none() { return (result,saved); }
    let mut lowered = b.clone();
    let mut tag = BTreeMap::new();
    for &n in result.keys() {
        let bb = g.at(n).block;
        let parent = lowered[bb].terminator().source_info.scope;
        let mut scope = lowered.source_scopes[parent].clone();
        scope.parent_scope = Some(parent);
        let id = lowered.source_scopes.push(scope);
        lowered.basic_blocks.as_mut_preserves_cfg()[bb].terminator_mut().source_info.scope = id;
        tag.insert(id.index(), n);
    }
    let mut locals = BTreeMap::new();
    let mut suspends = BTreeMap::new();
    if lowered.coroutine.is_some() {
        // Preserve the original local number through state transformation.
        // A coroutine layout contains field types and source scopes, but no
        // longer the local numbers in the borrow-checked MIR.
        for (local, decl) in lowered.local_decls.iter_enumerated_mut() {
            let parent = decl.source_info.scope;
            let mut scope = lowered.source_scopes[parent].clone();
            scope.parent_scope = Some(parent);
            decl.source_info.scope = lowered.source_scopes.push(scope);
            locals.insert(decl.source_info.scope.index(),local.index());
        }
        for (bb,block) in lowered.basic_blocks.as_mut_preserves_cfg().iter_enumerated_mut() {
            let term = block.terminator_mut();
            if matches!(term.kind, Term::Yield { .. }) {
                let parent = term.source_info.scope;
                let mut scope = lowered.source_scopes[parent].clone();
                scope.parent_scope = Some(parent);
                term.source_info.scope = lowered.source_scopes.push(scope);
                suspends.insert(term.source_info.scope.index(), b.terminator_loc(bb));
            }
        }
    }
    rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut lowered);
    if let Some(layout) = lowered.coroutine_layout_raw() {
        for (variant,fields) in layout.variant_fields.iter_enumerated() {
            let info = layout.variant_source_info[variant];
            let at = suspends.get(&info.scope.index()).and_then(|&loc| g.id(loc));
            let base = saved.len();
            for &field in fields {
                let decl = &layout.field_tys[field];
                let place = locals.get(&decl.source_info.scope.index()).copied();
                let origin = if place.is_some() { SavedOrigin::Local }
                    else if decl.ty.is_bool() { SavedOrigin::DropFlag }
                    else if matches!(decl.ty.kind(), ty::Alias(a)
                        if tcx.lang_items().async_drop_in_place_fn().is_some_and(|f| Some(f) == tcx.opt_parent(a.kind.def_id()))) {
                        SavedOrigin::DropFuture
                    } else { SavedOrigin::Unknown };
                let suspension = if at.is_some() { Suspension::Yield } else { Suspension::Unknown };
                saved.push(Saved { origin, suspension, variant: variant.index(), field: field.index(), at, place,
                    name: layout.field_names[field].map(|n| n.to_string()), row: source::row(tcx,info.span) });
            }
            // expand_async_drops inserts Yield points after borrow
            // checking. They suspend with the drop future in the layout.
            if at.is_none() && saved[base..].iter().any(|s| s.origin == SavedOrigin::DropFuture) {
                for s in &mut saved[base..] { s.suspension = Suspension::AsyncDrop; }
            }
        }
    }
    let lowering=Lowering::new(tcx,b,&lowered,&locals);
    let mut levels: BTreeMap<Point, Vec<BasicBlock>> = BTreeMap::new();
    // Even unreachable landing pads may contain drops. A triangle is
    // evidence of destruction only on a normal path.
    for (bb, data) in mir::traversal::preorder(&lowered) {
        if data.is_cleanup { continue; }
        let term = data.terminator();
        let Some(&n) = tag.get(&term.source_info.scope.index()) else { continue };
        levels.entry(n).or_default().push(bb);
        let record = result.get_mut(&n).unwrap();
        // Open drops can end in a call to Drop::drop. For a Box whose
        // contents moved, this is the only destruction still required.
        if let Term::Call { ref func,ref args,.. } = term.kind {
            let destructor = tcx.lang_items().drop_trait().and_then(|d|tcx.associated_item_def_ids(d).first().copied());
            if func.const_fn_def().is_some_and(|(id,_)|Some(id)==destructor) {
                record.blocks.push(bb.index());
                let owner=args.first().and_then(|a|a.node.place())
                    .map(|q|q.project_deeper(&[mir::ProjectionElem::Deref],tcx))
                    .and_then(|q|lowering.original(q,lowered.terminator_loc(bb)));
                let Some(q)=owner else {record.unmapped.push(bb.index());continue};
                let slot=p.intern(q);
                record.destructors.entry(slot).or_default().blocks.push(bb.index());
            }
        }
        let Term::Drop { place, .. } = term.kind else { continue };
        record.blocks.push(bb.index());
        let Some(q)=lowering.original(place,lowered.terminator_loc(bb)) else {
            record.unmapped.push(bb.index());
            continue;
        };
        let part=p.intern(q);
        record.parts.entry(part).or_default().blocks.push(bb.index());
    }

    let excluded=paths::excluded(tcx,&lowered,b.local_decls.len(),&levels);
    let possible=|from,to| !excluded.blocks.contains(&from) && !excluded.blocks.contains(&to)
            && !excluded.edges.contains(&(from,to));
    for (n, record) in &mut result {
        if record.blocks.is_empty() { continue; }
        let region = &levels[n];
        // Is there an entrance which can leave this ladder without
        // encountering one of these blocks? Ask once for the whole
        // ladder and once per actual destination of a destructor.
        let frequency=|blocks:&[usize]| {
            if blocks.iter().all(|&x|excluded.blocks.contains(&BasicBlock::from_usize(x))) {
                return Frequency::Never;
            }
            let mut can_skip = BTreeSet::new();
            loop {
                let mut changed = false;
                for &bb in region.iter().rev() {
                    if can_skip.contains(&bb) || blocks.contains(&bb.index()) { continue; }
                    let skip = lowered[bb].terminator().successors().any(|succ|
                        !lowered[succ].is_cleanup && possible(bb,succ) && (!region.contains(&succ) || can_skip.contains(&succ)));
                    if skip { changed |= can_skip.insert(bb); }
                }
                if !changed { break; }
            }
            let incoming = lowered.basic_blocks.predecessors();
            if can_skip.iter().any(|&bb| bb == mir::START_BLOCK ||
                incoming[bb].iter().any(|pred| !region.contains(pred) && !lowered[*pred].is_cleanup && possible(*pred,bb))) {
                Frequency::Sometimes
            } else { Frequency::Always }
        };
        record.frequency=frequency(&record.blocks);
        for part in record.parts.values_mut().chain(record.destructors.values_mut()) {
            part.frequency=if part.blocks==record.blocks {record.frequency} else {frequency(&part.blocks)};
        }
    }
    (result,saved)
}

/// A Box may still need to free its allocation after a move out
/// of it. Record the fate of the payload separately from the call
/// on the allocation, with the same inputs on this way out.
#[derive(Debug,Clone,Serialize)]
pub(crate) struct Contents {
    pub slot:Slot,
    pub frequency:Frequency,
    pub moved:Vec<Taken>,
}

/// One occurrence per place and entrance to shared cleanup. The
/// elaborated instruction names what is dropped. The incoming values
/// tell which of its flags can still be set on this way out.
#[derive(Debug,Clone,Serialize)]
pub(crate) struct DropSite {
    pub at: Point,
    /// MIR operand whose drop glue covers this value.
    pub instruction:Slot,
    pub place: Slot,
    pub jump: Option<Point>,
    pub inputs: Vec<At>,
    pub frequency: Frequency,
    pub lost: Vec<Taken>,
    #[serde(skip_serializing_if="Option::is_none")]
    contents:Option<Contents>,
    /// A field may also have its own dot. Every member still supplies
    /// evidence for the single outcome of its owner's scope.
    pub member: bool,
    /// An intact enum field can have open drop glue for its payload.
    /// Keep the compiler's destruction at `place` and name the field
    /// whose whole value enters that glue on this exit.
    pub intact:Option<Slot>,
    /// The owner leaves, but the remaining values have their own
    /// destruction. They do not constitute a drop of the whole owner.
    pub in_parts: bool,
    pub owner: Option<(Slot,Frequency)>,
    pub variants: Option<BTreeSet<usize>>,
    /// The drop is certain if this payload exists. It is the existence
    /// of the payload that is still conditional on a discriminant test.
    pub guarded: bool,
    /// Each of the surviving variants contributes at most one
    /// member. Some variants can have no action at all.
    pub cover:Option<TagCoverage>,
    discriminant: Option<rustviz_words::Fork>,
    /// Each tested prefix of this place, its required variant and
    /// every tag arriving on the way into this cleanup.
    pub tested:Vec<(Slot,usize,BTreeSet<usize>)>,
}

/// The raw ladder can contain more than one variant and an entire
/// family of fields. The public result always carries the decision
/// behind a conditional destruction of the owner or a surviving part.
#[derive(Clone,Copy,Debug,Serialize)]
pub(crate) enum Outcome {
    Whole(Option<rustviz_words::Frequency>),
    InParts(Option<rustviz_words::Frequency>),
}

#[derive(Clone,Copy,Debug,Serialize)]
pub(crate) struct UnprovedDrop {
    point:Point,
    jump:Option<Point>,
    place:Slot,
}

#[derive(Clone,Debug,Serialize)]
pub(crate) struct Cleanup {
    #[serde(flatten)]
    raw:DropSite,
    pub outcome:Result<Outcome,UnprovedDrop>,
}

impl std::ops::Deref for Cleanup {
    type Target=DropSite;
    fn deref(&self)->&DropSite {&self.raw}
}

impl Destruction {
    /// An intact owner can still have open glue. A value drop covers
    /// the field, its parent or a payload inside it. A separate call
    /// to Drop::drop (such as a Box release) covers only its own place
    /// and cannot stand for a destruction of its contents.
    fn drops_field(&self,vars:&[Variable],field:&PlaceId)->bool {
        self.parts.iter().any(|(&s,part)|part.frequency!=Frequency::Never &&
            (vars[s].key.contains(field) || field.contains(&vars[s].key))) ||
        self.destructors.iter().any(|(&s,part)|part.frequency!=Frequency::Never &&
            field.contains(&vars[s].key))
    }

    /// A move out of a nested Box can leave several explicit
    /// deallocations for a single payload.
    fn payload(&self,pointees:&BTreeMap<Slot,Slot>,owner:Slot)->Option<Slot> {
        let mut slot=*pointees.get(&owner)?;
        while self.destructors.contains_key(&slot) {
            slot=*pointees.get(&slot)?;
        }
        Some(slot)
    }
}

#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize)]
pub(crate) enum TagCoverage { SomeTags, AllTags }

/// The move state of a field within a variant says nothing about
/// which variant is active. To count these parts together, require
/// a single varying discriminant and a distinct tag per part.
fn variant_members(parts:&[DropSite])->Option<TagCoverage> {
    let mut tags=BTreeSet::new();
    let mut choice=None;
    for c in parts.iter().filter(|c|c.member) {
        if !c.guarded || c.intact.is_some() {return None}
        let mut tests=c.tested.iter().filter(|(_,_,set)|set.len()>1);
        let (s,tag,set)=tests.next()?;
        if tests.next().is_some() || !tags.insert(*tag) {return None}
        if choice.replace((s,set)).is_some_and(|old|old!=(s,set)) {return None}
    }
    Some(if *choice?.1==tags {TagCoverage::AllTags} else {TagCoverage::SomeTags})
}

impl DropSite {
    /// One cleanup can cover the owner or several individual
    /// fields. An internal step of a ladder has no separate claim.
    pub(super) fn value(&self)->Option<(Slot,Frequency)> {
        if self.in_parts {self.member.then(||self.member_value())}
        else {Some(self.subject())}
    }

    fn outcome(&self,t:&Table)->Result<Outcome,UnprovedDrop> {
        use rustviz_words::Frequency as F;
        let Some((place,frequency))=self.value() else {return Ok(Outcome::InParts(None))};
        let (place,frequency)=self.contents_of(place).map_or((place,frequency),|v|(v.slot,v.frequency));
        let rate=match frequency {
            Frequency::Never=>None,
            Frequency::Always=>Some(F::Always),
            Frequency::Sometimes=>{
                let fork=if self.guarded && place==self.place {self.discriminant}
                    else {t.value_choice(place,&self.inputs)};
                let proof=fork.ok_or(UnprovedDrop {point:self.at,jump:self.jump,place})?;
                Some(F::Conditional(proof))
            }
        };
        Ok(if self.in_parts {Outcome::InParts(rate)} else {Outcome::Whole(rate)})
    }

    pub fn member_value(&self)->(Slot,Frequency) {
        self.intact.map_or((self.place,self.frequency),|s|(s,Frequency::Always))
    }

    pub fn contents_of(&self,owner:Slot)->Option<&Contents> {
        self.contents.as_ref().filter(|_|owner==self.place)
    }

    pub fn subject(&self)->(Slot,Frequency) {
        self.owner.unwrap_or((self.place,self.frequency))
    }
}

/// Rustc sometimes uses whole-value drop glue for the other variants
/// and open drop glue for a variant that lost its payload. If each such
/// variant has just one droppable part, those instructions are alternatives,
/// not siblings. A ladder dropping several surviving fields keeps each one.
fn alternatives(d:&Destruction,vars:&[Variable])->bool {
    if !d.parts.contains_key(&d.place) || d.parts.len()<2 || !d.destructors.is_empty() {return false;}
    let mut seen=BTreeSet::new();
    d.parts.keys().filter(|&&s|s!=d.place).all(|&s| {
        let key=&vars[d.place].key;
        key.contains(&vars[s].key) && matches!(&vars[s].key.projection[key.projection.len()..],
            [Part::Downcast(i),Part::Field(_)] if seen.insert(*i))
    })
}

pub(super) fn occurrences<'tcx>(tcx:TyCtxt<'tcx>,b:&Body<'tcx>,raw:&[Place<'tcx>],t:&Table,
    fields:&BTreeMap<Slot,Vec<Slot>>) -> Vec<Cleanup> {
    let (g,source,vars,flow,drops)=(&t.graph,&t.source,&t.vars,&t.flow,&t.destruction);
    let tags=paths::incoming(tcx,b,raw,t);
    let origins=&source.cleanup;
    let mut effects=vec![];
    let pointees=vars.iter().enumerate().filter_map(|(s,v)| {
        let p=v.parent?;
        (vars[p].ty.is_box && v.key.projection.last()==Some(&Part::Deref)).then_some((p,s))
    }).collect::<BTreeMap<_,_>>();
    for (&n,drop) in drops {
        let single=Entrances::from([(None,BTreeSet::from([At::Before(n)]))]);
        let ways=origins.get(&n).unwrap_or(&single);
        // On replacement the old value can be intact even when
        // rustc dispatches to different instructions to destroy it.
        // The incoming move paths decide that question.
        let alternatives=!drop.replaced && alternatives(drop,vars);
        for (&jump,entries) in ways {
            let selection=tags.get(&(n,jump,vars[drop.place].root()));
            let variants=selection.map(|x|&x.possible);
            let incoming=|s|entries.iter().map(move |&at|flow.certainty(g,s,at));
            let inputs=entries.iter().copied().collect::<Vec<_>>();
            let mut opened=BTreeSet::new();
            let mut payloads=BTreeMap::new();
            // Replacing a Box and leaving its scope both release the
            // allocation. The payload can already have moved in either case.
            for (&owner,method) in &drop.destructors {
                if method.frequency==Frequency::Never || !incoming(owner).any(|v|v.present) {continue}
                let Some(slot)=drop.payload(&pointees,owner) else {continue};
                if incoming(slot).any(|v|v.partial) {
                    if incoming(owner).all(|v|v.present && !v.absent) &&
                        t.separate_fields(drop,slot,&inputs) {opened.insert(owner);}
                } else if let Some(contents)=t.remaining(drop,slot,&inputs) {
                    payloads.insert(owner,contents);
                }
            }
            let start=effects.len();
            let mut record=|s:Slot,instruction:Slot,lowered:Frequency| {
                let present=incoming(s).any(|v|v.present);
                let destructor=drop.destructors.contains_key(&s);
                // Lowering answers whether the instruction runs. A claim
                // about owning its argument also requires the borrow
                // checker's incoming state, including imaginary edges.
                // The allocation can outlive moves out of its contents.
                let missing=incoming(s).any(|v|v.absent || v.partial && !destructor);
                let incomplete=!destructor && entries.iter().all(|&at|flow.incomplete(g,s,at));
                let mut selected=Frequency::Always;
                let mut tested=vec![];
                let mut discriminant=None;
                let mut q=s;
                while let Some(parent)=vars[q].parent {
                    if let Some(Part::Downcast(i))=vars[q].key.projection.last() {
                        if let Some(test)=tags.get(&(n,jump,parent)) {
                            tested.push((parent,*i,test.possible.clone()));
                            if !test.possible.contains(i) {
                                selected=Frequency::Never;
                            } else if test.possible.len()>1 && selected!=Frequency::Never {
                                selected=Frequency::Sometimes;
                                discriminant=test.choices.get(i).copied().or(discriminant);
                            }
                        }
                    }
                    q=parent;
                }
                if alternatives && tested.is_empty() {selected=Frequency::Sometimes;}
                // The same conditional ladder can serve several exits.
                // A particular entrance may rule out either alternative.
                let frequency=if lowered==Frequency::Never || !present || incomplete || selected==Frequency::Never {
                    Frequency::Never
                } else if missing || selected==Frequency::Sometimes {Frequency::Sometimes}
                else {Frequency::Always};
                // The ladder can contain a whole-enum branch for tags
                // excluded on this particular exit. The field branches
                // still have their own proofs from the discriminant.
                let guarded=!drop.replaced && !tested.is_empty() && frequency==Frequency::Sometimes &&
                    present && !missing && selected==Frequency::Sometimes;
                let mut lost=Vec::new();
                if frequency==Frequency::Never && !drop.replaced && selected!=Frequency::Never &&
                    (incomplete || !present && entries.iter().all(|&at| !flow.can_skip_move(g,s,at))) {
                    for &at in entries {
                        for m in flow.moves(g,vars,s,at) {
                            if !lost.contains(&m) {lost.push(m);}
                        }
                    }
                }
                let contents=if frequency==Frequency::Never {None} else {payloads.remove(&s)};
                effects.push(DropSite {at:n,place:s,instruction,jump,inputs:inputs.clone(),frequency,lost,contents,
                    variants:variants.cloned(),guarded,cover:None,discriminant,tested,owner:None,member:false,intact:None,in_parts:false});
            };
            if drop.blocks.is_empty() {record(drop.place,drop.place,drop.frequency);}
            // A destructor normally covers its own contents. Opening
            // a Box here keeps the deallocation in the evidence and
            // visits its field drops on this same entrance.
            for (&s,part) in drop.destructors.iter().chain(&drop.parts) {
                if drop.destructors.keys().any(|&p|p!=s && !opened.contains(&p) && vars[p].key.contains(&vars[s].key)) {continue;}
                // Moving a field with no destructor of its own can
                // leave one Drop of the product in MIR. Ask about the
                // ownership of each value that instruction will drop.
                let mut pending=vec![s];
                while let Some(q)=pending.pop() {
                    if let Some(parts)=fields.get(&q) {
                        let split=entries.iter().any(|&at|flow.certainty(g,q,at).partial &&
                            flow.moves(g,vars,q,at).any(|m|!vars[m.operand].ty.needs_drop &&
                                vars[q].key.contains(&vars[m.operand].key)));
                        if split {
                            pending.extend(parts.iter().rev());
                            continue
                        }
                    }
                    record(q,s,part.frequency);
                }
            }
            // An open ladder can contain several fields, an element
            // and a subslice, or a choice of payloads. Attribute all of
            // them to the one local whose storage ends. A replacing
            // drop has no such effect on the local's scope.
            if drop.replaced {
                // The field instructions already account for every
                // value that survives in an opened allocation.
                for c in &mut effects[start..] {
                    c.in_parts=opened.contains(&c.place);
                }
                // If the entire old value is intact, internal choices
                // in its drop glue cannot make replacement optional.
                if incoming(drop.place).all(Value::whole) {
                    for c in &mut effects[start..] {
                        if c.frequency!=Frequency::Never && c.place!=drop.place {
                            c.owner=Some((drop.place,Frequency::Always));
                        }
                    }
                }
                continue;
            }
            let parts=&mut effects[start..];
            let root=vars[drop.place].root();
            let split=parts.iter().any(|c|c.place!=root);
            if !split && opened.is_empty() {continue;}
            let remaining=parts.iter().any(|c|c.frequency!=Frequency::Never);
            // When the whole is unconditionally there, a discriminant
            // can choose its drop glue without any choice of whether to
            // drop the variable. If only particular fields survive, each
            // surviving field has its own outcome instead.
            let whole=incoming(root).all(Value::whole);
            // A compulsory field instruction can still be about a
            // conditional value. Keep its own name and state in that
            // case, rather than making one claim for the whole.
            let whole_missing=incoming(root).any(|v|v.absent) &&
                !parts.iter().any(|c|c.place!=c.instruction || c.frequency==Frequency::Always ||
                    c.place!=root && drop.parts.get(&c.place).is_some_and(|p|p.frequency==Frequency::Always));
            let environment=vars[root].storage==Storage::Capture;
            // The whole-value arm must still be reachable on this
            // exit. A known variant can leave just its surviving fields.
            let alternative=alternatives && parts.iter().any(|c|
                c.place==drop.place && c.frequency!=Frequency::Never);
            let in_parts=environment || remaining && !whole && !whole_missing && !alternative;
            let total=if !remaining {Frequency::Never}
                else if whole {Frequency::Always}
                else {Frequency::Sometimes};
            let mut fields=BTreeSet::new();
            for part in parts.iter_mut() {
                part.in_parts=in_parts;
                part.owner=Some((root,total));
                if !in_parts || part.place==root || opened.contains(&part.place) || part.frequency==Frequency::Never {continue;}
                // The same instruction can serve several exits. A move
                // in one makes rustc open the enum in the others too.
                // On a way that owns the field, a test choosing *how*
                // to drop it is not a choice whether to drop it. An
                // enclosing downcast would itself require a tag proof.
                part.intact=part.tested.iter().rev().map(|x|x.0).find(|&s|
                    s!=root && vars[s].key.projection.iter().all(|p|matches!(p,Part::Field(_))) &&
                    incoming(s).all(Value::whole));
                part.member=fields.insert(part.member_value().0);
            }
            if let Some(cover)=variant_members(parts) {
                for c in parts.iter_mut().filter(|c|c.member) {c.cover=Some(cover);}
            }
        }
    }
    effects.into_iter().map(|raw|Cleanup {outcome:raw.outcome(t),raw}).collect()
}

/// Distinct compiler outcomes of a single written scope boundary.
/// A bare StorageDead after a Drop supplies no second outcome.
#[derive(Default)]
pub(crate) struct ExitEffect {
    explicit:BTreeMap<Point,(rustviz_words::ScopeDrop,Trail)>,
    bare:Vec<(Point,Trail)>,
    values:BTreeMap<Point,Slot>,
    moved:BTreeMap<Point,Vec<Taken>>,
}

#[derive(Clone,Default)]
pub(crate) struct ExitProof {
    cases:BTreeMap<Point,rustviz_words::ScopeDrop>,
    values:BTreeMap<Point,Slot>,
    moved:BTreeMap<Point,Vec<Taken>>,
    choices:BTreeMap<(Point,Point),rustviz_words::Fork>,
}

impl ExitEffect {
    pub fn include(&mut self,point:Point,effect:&rustviz_words::ScopeDrop,already_ended:bool,way:Trail,value:Option<Slot>,moved:Option<&[Taken]>) {
        if !matches!(effect,rustviz_words::ScopeDrop::None) {
            if let Some(s)=value {self.values.insert(point,s);}
            if let Some(lost)=moved {self.moved.insert(point,lost.to_vec());}
            self.explicit.insert(point,(effect.clone(),way));
        } else if !already_ended {self.bare.push((point,way));}
    }

    pub fn prove(mut self,t:&Table,routes:&Trails<'_>)->Result<ExitProof,[Point;2]> {
        use rustviz_words::ScopeDrop as E;
        // A drop and the end of storage can be in different operations.
        // An unqualified StorageDead represents a way of skipping the
        // drop only if it can be reached without an explicit outcome.
        if self.explicit.is_empty() {return Ok(ExitProof::default())}
        for (point,way) in self.bare {
            let mut bypass=false;
            t.graph.visit([point],Direction::Backward,false,|n| {
                if bypass || self.explicit.contains_key(&n) {return false;}
                let before=&t.graph.nodes[n].before;
                bypass=before.is_empty() || before.iter().any(|&e|t.graph.edges[e].again);
                !bypass
            });
            if bypass {self.explicit.insert(point,(E::None,way));}
        }
        let mut proof=ExitProof {values:self.values,moved:self.moved,..Default::default()};
        let skipped=self.explicit.iter().filter(|(_, (outcome,_))|matches!(outcome,E::Moved{..}|E::Partial{..}|E::None))
            .map(|(&p,(_,way))|(p,*way)).collect::<Vec<_>>();
        for (n,(outcome,way)) in self.explicit {
            if matches!(outcome,E::Dropped{..}) {
                for &(m,other) in &skipped {
                    let choice=routes.split(way,other).ok_or([n,m])?;
                    proof.choices.insert((n,m),choice);
                }
            }
            proof.cases.insert(n,outcome);
        }
        Ok(proof)
    }
}

impl ExitProof {
    /// Give StorageDead the same subject as the destruction on this
    /// visit. Preserve the ordinary owner if the inputs disagree.
    pub fn value(&self,nodes:&BTreeSet<Point>)->Option<Slot> {
        if self.values.is_empty() {return None}
        let mut inputs=self.cases.keys().filter(|n|nodes.contains(n)).map(|n|self.values.get(n).copied());
        let first=inputs.next()??;
        inputs.all(|other|other==Some(first)).then_some(first)
    }

    /// As with a stretch between a split and a join, only the visits
    /// passing through this graph node contribute. Separate branches
    /// can end at separate nodes even at the very same closing brace.
    pub fn on(&self,t:&Table,nodes:&BTreeSet<Point>,row:impl Fn(&Taken)->usize)->rustviz_words::ScopeDrop {
        use rustviz_words::{NonEmpty,ScopeDrop as E};
        let mut dropped=None;
        let mut skipped=None;
        let mut moved=BTreeSet::new();
        let mut partial=false;
        for (&n,effect) in &self.cases {
            if !nodes.contains(&n) {continue;}
            match effect {
                E::IfPresent(_)=>return effect.clone(),
                E::Dropped{..}=>dropped=Some((n,effect)),
                E::None=>skipped=Some(n),
                E::Moved{lines}|E::Partial{lines}=>{
                    skipped.get_or_insert(n);
                    partial |= matches!(effect,E::Partial{..});
                    if let Some(lost)=self.moved.get(&n) {
                        moved.extend(lost.iter().map(|m|t.printed(row(m)).unwrap()));
                    } else {
                        moved.extend(lines.as_slice());
                    }
                }
            }
        }
        if let Some((a,effect))=dropped {
            return match skipped {
                Some(b)=>E::IfPresent(self.choices[&(a,b)]),
                None=>effect.clone(),
            };
        }
        if skipped.is_some_and(|n|matches!(self.cases[&n],E::None)) {return E::None;}
        NonEmpty::collect(moved).map_or(E::None,|lines|if partial {E::Partial{lines}} else {E::Moved{lines}})
    }
}

impl Table {
    /// A checked-only alternative can take a different field, even
    /// when only one of the siblings needs drop glue on normal paths.
    /// A sentence naming just the remaining type can cover both.
    fn one_remaining(&self,c:&Cleanup)->bool {
        let (s,rate)=c.member_value();
        let d=&self.destruction[&c.at];
        let item=&self.vars[s];
        let product=|v:&Variable|v.key.projection.iter().all(|p|matches!(p,Part::Field(_)));
        if rate!=Frequency::Sometimes || !product(item) ||
            !d.parts.get(&s).is_some_and(|p|p.frequency==Frequency::Always) {return false}
        let mut fields=BTreeSet::from([s]);
        for &at in &c.inputs {
            for m in self.flow.moves(&self.graph,&self.vars,item.root(),at) {
                let v=&self.vars[m.operand];
                if !d.parts.contains_key(&m.operand) && product(v) && item.ty.spelling==v.ty.spelling &&
                    !item.key.contains(&v.key) && !v.key.contains(&item.key) {
                    fields.insert(m.operand);
                }
            }
        }
        let fields=fields.into_iter().collect::<Vec<_>>();
        fields.len()>1 && self.flow.part_counts(&self.graph,&self.source,&fields,&c.inputs)==Some(BTreeSet::from([1]))
    }

    /// A conditional payload need not be mentioned twice. Where
    /// several parts can remain, the owner can speak for the whole
    /// group only with a proof covering every entrance.
    pub fn common_fate(&self,columns:&BTreeSet<Slot>)->BTreeMap<usize,rustviz_words::ScopeDrop> {
        use rustviz_words::{ScopeDrop as Effect,Frequency as Rate};
        let mut groups=BTreeMap::<(Point,Option<Point>),Vec<usize>>::new();
        for (id,c) in self.cleanup.iter().enumerate() {
            let (part,_)=c.member_value();
            if c.member && !columns.contains(&part) && self.vars[part].captured.is_none() &&
                self.vars[c.subject().0].storage!=Storage::Capture {
                groups.entry((c.at,c.jump)).or_default().push(id);
            }
        }
        let mut joint=BTreeMap::new();
        for mut ids in groups.into_values() {
            // A definite unnamed field can state its type with the
            // scope. A conditional one cannot speak for the owner
            // when a named sibling has its own separate outcome.
            let total=ids.len();
            ids.retain(|&id|!self.vars[self.cleanup[id].member_value().0].named_field());
            let Some(&id)=ids.first() else {continue};
            let first=&self.cleanup[id];
            if let Some(cover)=first.cover {
                // Count even the members with separate columns in
                // the proof. Only the complete set can name the one
                // surviving type. Order alternatives by declaration.
                let selected=|i:usize|self.cleanup[i].tested.iter().find(|(_,_,tags)|tags.len()>1).unwrap();
                if cover!=TagCoverage::AllTags || ids.len()!=selected(id).2.len() {continue}
                ids.sort_by_key(|&i|selected(i).1);
                let mut types=vec![];
                for &i in &ids {
                    let name=&self.vars[self.cleanup[i].place].ty.spelling;
                    if !types.contains(name) {types.push(name.clone());}
                }
                let noun=rustviz_words::DropTypes(rustviz_words::NonEmpty::collect(types).unwrap());
                for i in ids {joint.insert(i,Effect::Dropped {noun:noun.clone()});}
                continue
            }
            let single=if ids.len()==1 {
                if total!=1 && first.member_value().1!=Frequency::Always {continue}
                self.one_remaining(first)
            } else {
                if ids.len()!=total || ids.iter().any(|&id|self.cleanup[id].member_value().1!=Frequency::Sometimes) {continue}
                let slots=ids.iter().map(|&id|self.cleanup[id].member_value().0).collect::<Vec<_>>();
                let Some(counts)=self.flow.part_counts(&self.graph,&self.source,&slots,&first.inputs) else {continue};
                if counts.iter().all(|&n|n==0 || n==slots.len()) {false}
                else if counts==BTreeSet::from([1]) &&
                    ids.iter().all(|&i|self.cleanup[i].tested.iter().all(|(_,_,tags)|tags.len()==1)) &&
                    slots.iter().all(|&s|self.vars[s].ty.spelling==self.vars[slots[0]].ty.spelling) {true}
                else {continue}
            };
            for id in ids {
                let c=&self.cleanup[id];
                let Ok(Outcome::InParts(Some(rate)))=c.outcome else {continue};
                let then=match rate {
                    Rate::Conditional(f) if !single=>Effect::IfPresent(f),
                    _=>Effect::Dropped {noun:self.vars[c.member_value().0].ty.spelling.clone().into()},
                };
                joint.insert(id,then);
            }
        }
        joint
    }
}

/// A field has a separate move path, even when a single Drop of
/// its owner performs all cleanup. The point and jump of that Drop
/// identify the storage whose lifetime ends.
#[derive(Debug,Serialize)]
pub(crate) struct FieldEnd {
    pub cleanup:usize,
    pub slot:Slot,
    pub member:Option<usize>,
    pub fate:FieldFate,
}

#[derive(Debug,Serialize)]
pub(crate) enum FieldFate {
    Scope,
    Moved(Vec<Taken>),
    Drop(rustviz_words::Frequency),
}

impl Table {
    /// A move of a child is never a move of the whole, even if it
    /// happens to remove the only part needing destruction.
    pub fn consumes(&self,s:Slot,m:&Taken)->bool {
        self.vars[m.operand].key.contains(&self.vars[s].key)
    }

    fn whole_moves(&self,s:Slot,inputs:&[At])->Vec<Taken> {
        let mut moves=Vec::new();
        for &at in inputs {
            if self.flow.certainty(&self.graph,s,at).present ||
                self.flow.can_skip_move(&self.graph,s,at) {return vec![]}
            let n=moves.len();
            for m in self.flow.moves(&self.graph,&self.vars,s,at) {
                if !self.consumes(s,&m) {return vec![]}
                moves.push(m);
            }
            if moves.len()==n {return vec![]}
        }
        moves
    }

    /// Check the shape of each surviving drop. A downcast there
    /// would need a tag proof, an index a range proof. If no drop
    /// remains, even a move from a variant or array leaves just
    /// the allocation to release.
    fn separate_fields(&self,drop:&Destruction,slot:Slot,inputs:&[At])->bool {
        if !drop.unmapped.is_empty() {return false}
        let key=&self.vars[slot].key;
        for &s in drop.parts.keys() {
            let path=&self.vars[s].key;
            if !key.contains(path) {continue}
            let rest=&path.projection[key.projection.len()..];
            if rest.is_empty() || !rest.iter().all(|p|matches!(p,Part::Field(_))) {return false}
        }
        inputs.iter().any(|&at|self.flow.moves(&self.graph,&self.vars,slot,at)
            .any(|m|m.operand!=slot && key.contains(&self.vars[m.operand].key)))
    }

    /// A later store can have refilled a previously emptied Box.
    fn remaining(&self,drop:&Destruction,slot:Slot,inputs:&[At])->Option<Contents> {
        let values=||inputs.iter().map(|&at|self.flow.certainty(&self.graph,slot,at));
        if !values().any(|v|v.absent) {return None}
        if !values().any(|v|v.present) {
            let moved=self.whole_moves(slot,inputs);
            // Moving the Box itself also takes its contents. Require
            // a direct move on at least one path to distinguish an
            // emptied Box from a binding moved whole on every path.
            if !moved.iter().any(|m|m.operand==slot) {return None}
            return Some(Contents {slot,frequency:Frequency::Never,moved});
        }
        // To say the value may be dropped, there must be a drop
        // for it as well as a way of moving it out.
        if !drop.parts.keys().any(|&p|self.vars[slot].key.contains(&self.vars[p].key)) ||
            !inputs.iter().any(|&at|self.flow.moves(&self.graph,&self.vars,slot,at).any(|m|m.operand==slot)) {
            return None;
        }
        Some(Contents {slot,frequency:Frequency::Sometimes,moved:vec![]})
    }

    pub(super) fn field_ends(&self)->Vec<FieldEnd> {
        let mut groups=BTreeMap::<_,Vec<_>>::new();
        for (id,c) in self.cleanup.iter().enumerate() {
            let root=c.subject().0;
            if self.destruction[&c.at].replaced || self.routes.fields(root).is_empty() {continue}
            groups.entry((root,c.at,c.jump)).or_default().push(id);
        }
        let mut out=vec![];
        for ((root,at,_),ids) in groups {
            let first=ids[0];
            let inputs=&self.cleanup[first].inputs;
            for &s in self.routes.fields(root) {
                let v=&self.vars[s];
                let member=ids.iter().copied().find(|&id| {
                    let c=&self.cleanup[id];
                    c.member && c.member_value().0==s
                });
                let mut fate=FieldFate::Scope;
                if v.ty.needs_drop {
                    let moved=member.and_then(|i|self.cleanup[i].contents_of(s))
                        .map_or_else(||self.whole_moves(s,inputs),|value|value.moved.clone());
                    if !moved.is_empty() {fate=FieldFate::Moved(moved);}
                    else {
                        // An explicit field drop has its own frequency.
                        for &id in &ids {
                            let c=&self.cleanup[id];
                            let rate=match c.outcome {
                                Ok(Outcome::InParts(x)) if self.vars[c.member_value().0].key.contains(&v.key)=>x,
                                // A conditional owner can have an intact
                                // sibling even when a checked move prevents
                                // reading the whole product, provided the
                                // owner's destruction still reaches the field.
                                Ok(Outcome::Whole(x)) if self.destruction[&at].drops_field(&self.vars,&v.key)=>
                                    if x.is_some() && inputs.iter().all(|&at|
                                        self.flow.certainty(&self.graph,s,at).whole()) {
                                        Some(rustviz_words::Frequency::Always)
                                    } else { x },
                                _=>None,
                            };
                            if let Some(rate)=rate {fate=FieldFate::Drop(rate);break}
                        }
                    }
                }
                out.push(FieldEnd {cleanup:member.unwrap_or(first),slot:s,member,fate});
            }
        }
        out
    }
}
