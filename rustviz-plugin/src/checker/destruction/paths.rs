//! Which ways through a drop ladder are possible on this arm?
//!
//! Rustc can leave a variant test and a drop flag test in the MIR
//! even though their conjunction is impossible. Preserve the known
//! compiler flags separately for each possible discriminant. No user
//! values, conditions or initializers are evaluated here.
use super::*;
use rustc_mir_dataflow::{Analysis,JoinSemiLattice};
use mir::{Operand,StatementKind as S,Rvalue as R,SwitchTargetValue as Choice};

type Flags=BTreeMap<Local,bool>;

/// Which discriminant tests this value can have passed, separately
/// for each tag. A new write forgets those tests along with the tag.
#[derive(Clone,Debug,Default,PartialEq,Eq)]
struct Known {
    flags:Flags,
    tested:BTreeSet<BasicBlock>,
}

/// A missing tag is impossible. A missing bit is unknown.
#[derive(Clone,Debug,Default,PartialEq,Eq)]
struct Paths(BTreeMap<u128,Known>);

impl JoinSemiLattice for Paths {
    fn join(&mut self,other:&Self)->bool {
        let mut changed=false;
        for (&tag,bits) in &other.0 {
            if let Some(old)=self.0.get_mut(&tag) {
                let size=(old.flags.len(),old.tested.len());
                old.flags.retain(|k,v|bits.flags.get(k)==Some(v));
                old.tested.extend(&bits.tested);
                changed|=size!=(old.flags.len(),old.tested.len());
            } else {
                self.0.insert(tag,bits.clone());
                changed=true;
            }
        }
        changed
    }
}

struct Dispatch<'a,'tcx> {
    b:&'a Body<'tcx>,
    place:Place<'tcx>,
    variants:Vec<u128>,
    flags:BTreeSet<Local>,
}

#[derive(Clone,Copy)]
enum Test { Tag(BasicBlock), Flag(Local) }

fn subject<'tcx>(b:&Body<'tcx>,bb:BasicBlock)->Option<Place<'tcx>> {
    let Term::SwitchInt{discr,..}=&b[bb].terminator().kind else {return None};
    let S::Assign(pair)=&b[bb].statements.last()?.kind else {return None};
    if Some(pair.0)!=discr.place() {return None}
    let R::Discriminant(p)=pair.1 else {return None};
    Some(p)
}

fn includes<'tcx>(prefix:Place<'tcx>,place:Place<'tcx>)->bool {
    prefix.local==place.local && place.projection.starts_with(prefix.projection)
}

impl<'tcx> Dispatch<'_, 'tcx> {
    fn forget(&self,state:&mut Paths,write:Place<'tcx>) {
        if includes(write,self.place) {
            // A new value can have any tag. Information about the
            // generated flags remains available across the write.
            let mut iter=state.0.values().map(|x|&x.flags);
            let Some(mut common)=iter.next().cloned() else {return};
            for facts in iter {common.retain(|k,v|facts.get(k)==Some(v));}
            state.0=self.variants.iter().map(|&d|(d,Known{flags:common.clone(),..Known::default()})).collect();
        } else if let Some(l)=write.as_local().filter(|l|self.flags.contains(l)) {
            for bits in state.0.values_mut() {bits.flags.remove(&l);}
        }
    }
}

impl Test {
    fn on(self,state:&mut Paths,accept:impl Fn(u128)->bool) {
        match self {
            Self::Tag(bb)=>state.0.retain(|&t,x| {
                if !accept(t) {return false;}
                x.tested.insert(bb);
                true
            }),
            Self::Flag(l)=>{
                let (f,t)=(accept(0),accept(1));
                if f && t {return;}
                state.0.retain(|_,bits|f!=t && bits.flags.insert(l,t).is_none_or(|v|v==t));
            }
        }
    }
}

impl rustc_mir_dataflow::fmt::DebugWithContext<Dispatch<'_, '_>> for Paths {}

impl<'tcx> Analysis<'tcx> for Dispatch<'_, 'tcx> {
    type Domain=Paths;
    type SwitchIntData=Test;
    const NAME:&'static str="drop_variants";
    fn bottom_value(&self,_:&Body<'tcx>)->Paths {Paths::default()}
    fn initialize_start_block(&self,_:&Body<'tcx>,state:&mut Paths) {
        state.0.extend(self.variants.iter().map(|&t|(t,Known::default())));
    }
    fn apply_primary_statement_effect(&self,state:&mut Paths,stmt:&mir::Statement<'tcx>,_:Location) {
        // A fresh exclusive loan can write the selected enum, or
        // any of its ancestors, through a reference. Invalidate the
        // previous test here. A subsequent test of the place itself
        // can establish its tag again after that loan has ended.
        if let S::Assign(write)=&stmt.kind {
            if let R::Ref(_,mir::BorrowKind::Mut{..},p)=write.1 {self.forget(state,p);}
        }
        match &stmt.kind {
            S::Assign(write)=>if let Some(l)=write.0.as_local().filter(|l|self.flags.contains(l)) {
                let value=match &write.1 {
                    R::Use(Operand::Constant(c))=>c.const_.try_to_bool(),
                    _=>None,
                };
                if let Some(value)=value {
                    for bits in state.0.values_mut() {bits.flags.insert(l,value);}
                } else {self.forget(state,write.0);}
            } else {self.forget(state,write.0);},
            S::SetDiscriminant {place,..}=>self.forget(state,**place),
            S::StorageDead(l)|S::StorageLive(l)=>self.forget(state,Place::from(*l)),
            _=>{}
        }
    }
    fn apply_call_return_effect(&self,state:&mut Paths,_:BasicBlock,dest:mir::CallReturnPlaces<'_, 'tcx>) {
        dest.for_each(|p|self.forget(state,p));
    }
    fn apply_primary_terminator_effect<'mir>(&self,_:&mut Paths,term:&'mir mir::Terminator<'tcx>,_:Location)->mir::TerminatorEdges<'mir,'tcx> {
        // Imaginary predecessors affect borrow checking but cannot select
        // a destructor. They have already gone from the lowered body.
        match term.kind {
            Term::FalseEdge {real_target,..}|Term::FalseUnwind {real_target,..}=>mir::TerminatorEdges::Single(real_target),
            _=>term.edges(),
        }
    }
    fn get_switch_int_data(&self,bb:BasicBlock,d:&Operand<'tcx>)->Option<Test> {
        if subject(self.b,bb)==Some(self.place) {return Some(Test::Tag(bb));}
        let l=d.place()?.as_local()?;
        self.flags.contains(&l).then_some(Test::Flag(l))
    }
    fn apply_switch_int_edge_effect(&self,test:&mut Test,state:&mut Paths,v:Choice,targets:&mir::SwitchTargets) {
        test.on(state,|tag|match v {
            Choice::Normal(n)=>n==tag,
            Choice::Otherwise=>targets.iter().all(|(n,_)|n!=tag),
        });
    }
}

#[derive(Default)]
pub(super) struct Impossible {
    pub blocks:BTreeSet<BasicBlock>,
    pub edges:BTreeSet<(BasicBlock,BasicBlock)>,
}

fn stable<'tcx,K:Ord+Copy>(b:&Body<'tcx>,cases:&mut BTreeMap<K,BTreeSet<Point>>,
    place:impl Fn(K)->Place<'tcx>,lowered:bool) {
    // Writes through a pointer may replace the selected enum or
    // any enclosing value. A borrow of a field cannot change the
    // discriminant of its parent, only that of the field itself.
    let mut borrowed=BTreeMap::<Local,Vec<_>>::new();
    for data in b.basic_blocks.iter() {
        for stmt in &data.statements {
            let S::Assign(write)=&stmt.kind else {continue};
            // Lowering can erase the borrow constraints. On the
            // original body only a raw pointer can outlive them.
            let p=match write.1 {
                R::Ref(_,mir::BorrowKind::Mut{..},p) if lowered=>p,
                R::RawPtr(_,p)=>p,
                _=>continue,
            };
            borrowed.entry(p.local).or_default().push(p);
        }
    }
    cases.retain(|&k,_| {
        let at=place(k);
        !borrowed.get(&at.local).is_some_and(|xs|xs.iter().any(|&p|includes(p,at)))
    });
}

/// A shared tail merges the discriminants, although its callers may
/// know different ones. Query the very same test on the incoming edge
/// *before* the merge. A new write or mutable loan invalidates the test.
pub(super) type Tags=BTreeMap<(Point,Option<Point>,Slot),Selection>;

#[derive(Default)]
pub(super) struct Selection {
    pub possible:BTreeSet<usize>,
    tests:BTreeMap<BasicBlock,BTreeMap<usize,u128>>,
    pub choices:BTreeMap<usize,rustviz_words::Fork>,
}

impl Selection {
    fn include(&mut self,tags:&[(usize,u128)],paths:&Paths) {
        for &(i,d) in tags {
            let Some(path)=paths.0.get(&d) else {continue};
            self.possible.insert(i);
            for &bb in &path.tested {self.tests.entry(bb).or_default().insert(i,d);}
        }
    }

    /// Both tags reached this cleanup through a test of the *same*
    /// local. Its two different targets, free of imaginary edges,
    /// explain why this payload exists on just one of those paths.
    fn split(&self,b:&Body<'_>,source:&BodySource,i:usize)->Option<rustviz_words::Fork> {
        self.tests.iter().find_map(|(&bb,tags)| {
            let Term::SwitchInt{targets,..}=&b[bb].terminator().kind else {return None};
            let yes=targets.target_for_value(*tags.get(&i)?);
            let no=tags.values().map(|&d|targets.target_for_value(d)).find(|&t|t!=yes)?;
            let path=|to:BasicBlock|[bb.index(),to.index()];
            source.forks.between(&path(yes),&path(no))
        })
    }
}

pub(super) fn incoming<'tcx>(tcx:TyCtxt<'tcx>,b:&Body<'tcx>,raw:&[Place<'tcx>],t:&Table)->Tags {
    let (g,source,vars,drops)=(&t.graph,&t.source,&t.vars,&t.destruction);
    let mut cases=BTreeMap::<Slot,BTreeSet<Point>>::new();
    for (&n,d) in drops {
        // Open drop glue can test discriminants in several nested
        // places. Each test describes just the enum at that prefix.
        for &part in d.parts.keys() {
            let mut q=part;
            while let Some(parent)=vars[q].parent {
                if matches!(vars[q].key.projection.last(),Some(Part::Downcast(_))) &&
                   vars[parent].key.projection.iter().all(|p|matches!(p,Part::Field(_)|Part::Downcast(_))) {
                    cases.entry(parent).or_default().insert(n);
                }
                q=parent;
            }
        }
    }
    let mut result=Tags::new();
    if cases.is_empty() {return result;}
    stable(b,&mut cases,|s|raw[s],false);
    for (slot,sites) in cases {
        let place=raw[slot];
        let ty::Adt(adt,_)=*place.ty(b,tcx).ty.kind() else {continue};
        if !adt.is_enum() {continue;}
        let tags=adt.discriminants(tcx).map(|(i,d)|(i.index(),d.val)).collect::<Vec<_>>();
        let variants=tags.iter().map(|t|t.1).collect();
        let mut walk=Dispatch{b,place,variants,flags:BTreeSet::new()}.iterate_to_fixpoint(tcx,b,None).into_results_cursor(b);
        // All questions about this place share rustc's fixed point.
        let mut sample=|point| {
            let (from,to)=match point {
                Sample::Input(At::Before(n))=>{
                    walk.seek_before_primary_effect(g.at(n));
                    return walk.get().clone()
                }
                Sample::Input(At::Along(e))=>{
                    let edge=g.edges[e];
                    (g.at(edge.from),g.at(edge.to).block)
                }
                Sample::Input(At::Entering(..))=>unreachable!(),
                Sample::Edge(a,z)=>(b.terminator_loc(BasicBlock::from_usize(a)),BasicBlock::from_usize(z)),
            };
            walk.seek_after_primary_effect(from);
            let mut state=walk.get().clone();
            if from==b.terminator_loc(from.block) {
                let term=b[from.block].terminator();
                if let Term::SwitchInt {ref discr,ref targets}=term.kind {
                    if let Some(test)=walk.analysis().get_switch_int_data(from.block,discr) {
                        test.on(&mut state,|v|targets.target_for_value(v)==to);
                    }
                }
                if let mir::TerminatorEdges::AssignOnReturn {place,..}=term.edges() {
                    walk.analysis().apply_call_return_effect(&mut state,from.block,place);
                }
            }
            state
        };
        for n in sites {
            let single=Entrances::from([(None,BTreeSet::from([At::Before(n)]))]);
            for (&jump,edges) in source.cleanup.get(&n).unwrap_or(&single) {
                let mut entry=Selection::default();
                for &at in edges {entry.include(&tags,&sample(Sample::Input(at)));}
                if entry.possible.is_empty() {continue}
                if entry.possible.len()>1 {
                    let inputs=edges.iter().copied().collect::<Vec<_>>();
                    for &(i,tag) in &tags {
                        if !entry.tests.values().any(|t|t.contains_key(&i)) {continue}
                        // A rewrite on one arm can admit other variants
                        // without a second test. Find the written fork
                        // between an input proving the original tag and
                        // one allowing another tag without that proof.
                        let choice=entry.split(b,source,i).or_else(||t.witness_by(&inputs,|point|{
                            let paths=sample(point);
                            let tested=paths.0.get(&tag).is_some_and(|k|!k.tested.is_empty());
                            (tested,paths.0.keys().any(|&v|v!=tag))
                        }));
                        if let Some(f)=choice {entry.choices.insert(i,f);}
                    }
                }
                result.insert((n,jump,slot),entry);
            }
        }
    }
    result
}

/// Only ask for discriminants that rustc tests as part of an actual
/// drop. Only the compiler's extra locals can be its drop flags.
pub(super) fn excluded<'tcx>(tcx:TyCtxt<'tcx>,b:&Body<'tcx>,first_new:usize,
                             levels:&BTreeMap<Point,Vec<BasicBlock>>) -> Impossible {
    let mut result=Impossible::default();
    let mut cases=BTreeMap::<Local,BTreeSet<Point>>::new();
    for (&n,region) in levels {
        for &bb in region {
            if let Some(l)=subject(b,bb).and_then(|p|p.as_local()) {cases.entry(l).or_default().insert(n);}
        }
    }
    if cases.is_empty() {return result;}
    stable(b,&mut cases,Place::from,true);
    for (local,sites) in cases {
        let ty::Adt(adt,_)=*b.local_decls[local].ty.kind() else {continue};
        if !adt.is_enum() {continue}
        let region=sites.iter().flat_map(|n|&levels[n]);
        let flags=region.clone().filter_map(|&bb| {
            let Term::SwitchInt{discr,..}=&b[bb].terminator().kind else {return None};
            let l=discr.place()?.as_local()?;
            (l.index()>=first_new && b.local_decls[l].ty.is_bool()).then_some(l)
        }).collect();
        let variants=adt.discriminants(tcx).map(|(_,d)|d.val).collect();
        let mut walk=Dispatch{b,place:Place::from(local),variants,flags}.iterate_to_fixpoint(tcx,b,None).into_results_cursor(b);
        for &bb in region {
            walk.seek_before_primary_effect(b.terminator_loc(bb));
            if walk.get().0.is_empty() {result.blocks.insert(bb);continue;}
            let Term::SwitchInt{discr,targets}=&b[bb].terminator().kind else {continue};
            let Some(test)=walk.analysis().get_switch_int_data(bb,discr) else {continue};
            for &succ in targets.all_targets() {
                let mut path=walk.get().clone();
                test.on(&mut path,|v|targets.target_for_value(v)==succ);
                if path.0.is_empty() {result.edges.insert((bb,succ));}
            }
        }
    }
    result
}
