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

/// A missing tag is impossible. A missing bit is unknown.
#[derive(Clone,Debug,Default,PartialEq,Eq)]
struct Paths(BTreeMap<u128,Flags>);

impl JoinSemiLattice for Paths {
    fn join(&mut self,other:&Self)->bool {
        let mut changed=false;
        for (&tag,bits) in &other.0 {
            if let Some(old)=self.0.get_mut(&tag) {
                let n=old.len();
                old.retain(|k,v|bits.get(k)==Some(v));
                changed|=n!=old.len();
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
    local:Local,
    variants:Vec<u128>,
    flags:BTreeSet<Local>,
}

#[derive(Clone,Copy)]
enum Test { Tag, Flag(Local) }

fn subject(b:&Body<'_>,bb:BasicBlock)->Option<Local> {
    let Term::SwitchInt{discr,..}=&b[bb].terminator().kind else {return None};
    let S::Assign(pair)=&b[bb].statements.last()?.kind else {return None};
    if Some(pair.0)!=discr.place() {return None}
    let R::Discriminant(p)=pair.1 else {return None};
    p.as_local()
}

impl Dispatch<'_, '_> {
    fn forget(&self,state:&mut Paths,l:Local) {
        if l==self.local {
            // A new value can have any tag. Information about the
            // generated flags remains available across the write.
            let mut iter=state.0.values();
            let Some(mut common)=iter.next().cloned() else {return};
            for facts in iter {common.retain(|k,v|facts.get(k)==Some(v));}
            state.0=self.variants.iter().map(|&d|(d,common.clone())).collect();
        } else if self.flags.contains(&l) {
            for bits in state.0.values_mut() {bits.remove(&l);}
        }
    }
}

impl Test {
    fn on(self,state:&mut Paths,accept:impl Fn(u128)->bool) {
        match self {
            Self::Tag=>state.0.retain(|&t,_|accept(t)),
            Self::Flag(l)=>{
                let (f,t)=(accept(0),accept(1));
                if f && t {return;}
                state.0.retain(|_,bits|f!=t && bits.insert(l,t).is_none_or(|v|v==t));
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
        state.0.extend(self.variants.iter().map(|&t|(t,Flags::new())));
    }
    fn apply_primary_statement_effect(&self,state:&mut Paths,stmt:&mir::Statement<'tcx>,_:Location) {
        match &stmt.kind {
            S::Assign(write)=>if let Some(l)=write.0.as_local() {
                let value=match &write.1 {
                    R::Use(Operand::Constant(c)) if self.flags.contains(&l)=>c.const_.try_to_bool(),
                    _=>None,
                };
                if let Some(value)=value {
                    for bits in state.0.values_mut() {bits.insert(l,value);}
                } else {self.forget(state,l);}
            },
            S::SetDiscriminant {place,..}=>if let Some(l)=place.as_local() {self.forget(state,l);},
            S::StorageDead(l)|S::StorageLive(l)=>self.forget(state,*l),
            _=>{}
        }
    }
    fn apply_call_return_effect(&self,state:&mut Paths,_:BasicBlock,dest:mir::CallReturnPlaces<'_, 'tcx>) {
        dest.for_each(|p|if let Some(l)=p.as_local() {self.forget(state,l);});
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
        if subject(self.b,bb)==Some(self.local) {return Some(Test::Tag);}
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

fn stable(b:&Body<'_>,cases:&mut BTreeMap<Local,BTreeSet<Point>>) {
    // A write through a pointer can change the tag at any time.
    // Borrowing a field cannot change the tag of its enclosing value.
    for data in b.basic_blocks.iter() {
        for stmt in &data.statements {
            let S::Assign(write)=&stmt.kind else {continue};
            if let R::Ref(_,mir::BorrowKind::Mut{..},p)|R::RawPtr(_,p)=write.1 {
                if !p.projection.iter().any(|e|matches!(e,mir::ProjectionElem::Field(..))) {
                    cases.remove(&p.local);
                }
            }
        }
    }
}

/// A shared tail merges the discriminants, although its callers may
/// know different ones. Query the very same test on the incoming edge
/// *before* the merge. Only an untouched local can supply this proof.
pub(super) type Tags=BTreeMap<(Point,Option<Point>),BTreeSet<usize>>;

pub(super) fn incoming<'tcx>(tcx:TyCtxt<'tcx>,b:&Body<'tcx>,g:&Graph,source:&BodySource,
                              vars:&[Variable],drops:&BTreeMap<Point,Destruction>)->Tags {
    let mut cases=BTreeMap::<Local,BTreeSet<Point>>::new();
    for (&n,d) in drops {
        if vars[d.place].key.projection.is_empty() &&
            d.parts.keys().any(|&s|matches!(vars[s].key.projection.first(),Some(Part::Downcast(_)))) {
            cases.entry(vars[d.place].key.local).or_default().insert(n);
        }
    }
    let mut result=Tags::new();
    if cases.is_empty() {return result;}
    stable(b,&mut cases);
    for (local,sites) in cases {
        let ty::Adt(adt,_)=*b.local_decls[local].ty.kind() else {continue};
        if !adt.is_enum() {continue;}
        let tags=adt.discriminants(tcx).map(|(i,d)|(i.index(),d.val)).collect::<Vec<_>>();
        let variants=tags.iter().map(|t|t.1).collect();
        let mut walk=Dispatch{b,local,variants,flags:BTreeSet::new()}.iterate_to_fixpoint(tcx,b,None).into_results_cursor(b);
        for n in sites {
            let Some(ways)=source.cleanup.get(&n) else {
                walk.seek_before_primary_effect(g.at(n));
                let possible:BTreeSet<_>=tags.iter().filter_map(|&(i,d)|walk.get().0.contains_key(&d).then_some(i)).collect();
                if !possible.is_empty() {result.insert((n,None),possible);}
                continue;
            };
            for (&jump,edges) in ways {
                let mut possible=BTreeSet::new();
                for &at in edges {
                    let At::Along(e)=at else {unreachable!()};
                    let edge=g.edges[e];
                    let from=g.at(edge.from);
                    walk.seek_after_primary_effect(from);
                    let mut state=walk.get().clone();
                    if from==b.terminator_loc(from.block) {
                        let term=b[from.block].terminator();
                        if let Term::SwitchInt {ref discr,ref targets}=term.kind {
                            if let Some(test)=walk.analysis().get_switch_int_data(from.block,discr) {
                                test.on(&mut state,|v|targets.target_for_value(v)==g.at(edge.to).block);
                            }
                        }
                        if let mir::TerminatorEdges::AssignOnReturn {place,..}=term.edges() {
                            walk.analysis().apply_call_return_effect(&mut state,from.block,place);
                        }
                    }
                    possible.extend(tags.iter().filter_map(|&(i,d)|state.0.contains_key(&d).then_some(i)));
                }
                if !possible.is_empty() {result.insert((n,jump),possible);}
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
            if let Some(l)=subject(b,bb) {cases.entry(l).or_default().insert(n);}
        }
    }
    if cases.is_empty() {return result;}
    stable(b,&mut cases);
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
        let mut walk=Dispatch{b,local,variants,flags}.iterate_to_fixpoint(tcx,b,None).into_results_cursor(b);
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
