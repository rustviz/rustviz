//! A write can kill tracking of *r without ending the inferred
//! lifetime of a reference made through r. Obtain the latter directly
//! from rustc. In particular a CFG exit need not execute the loan, so
//! this is a statement about a region, never a new permission.
use super::*;
use crate::row_space::RowOf;
use rustc_borrowck::consumers::{calculate_borrows_out_of_scope_at_location, BorrowIndex};

#[derive(Serialize,Debug,PartialEq,Eq)]
pub(in super::super) struct Horizon {
    pub(in super::super) via:Named,
    pub(in super::super) kind:LoanKind,
    pub(in super::super) line:usize,
    loan:usize,
    region:u32,
    #[serde(serialize_with="location")]
    issue:Location,
    #[serde(serialize_with="location")]
    killed:Location,
    #[serde(serialize_with="location")]
    before:Location,
    #[serde(serialize_with="location")]
    after:Location,
    anchor:LocalEvidence,
}
#[derive(Serialize,Debug,PartialEq,Eq)]
enum LocalEvidence {
    Same,
    Receiver,
    Assigned { #[serde(serialize_with="location")] at:Location },
    Carries { local:usize, loan:usize },
}

impl state::State<'_, '_> {
    pub(super) fn horizons(&mut self,c:&Compiler<'_, '_>,out:&mut [Proven],rows:&marks::Rows){
        let seeds:Vec<_>=out.iter().filter_map(|p|{
            let Fact::End{loan,link:Some(link),..}=&p.fact else{return None};
            let via=match link{
                EndLink::Retired{base}|EndLink::Repointed{base}|EndLink::StorageKilled{base,..}|
                EndLink::Tracked{replacement:Some(base),..}=>base,
                _=>return None
            };
            let MarkWitness::Edge(kill,after)=p.domain.witness else{return None};
            let k=loan.index?;
            let (&issue,bd)=c.bwf.borrow_set.location_map().get_index(k)?;
            let borrowed=bd.borrowed_place();
            if bd.region().as_u32()!=loan.region || borrowed.local!=via.id.local ||
                !borrowed.is_indirect() || !via.id.contains(&PlaceId::new(c.tcx,borrowed)) ||
                !self.in_scope(k,kill,false) || self.in_scope(k,kill,true) ||
                !c.real_edge(kill,after) || c.shadowed.contains(&via.id.local) {return None}
            let region=c.raw.regions.get(&loan.region)?;
            if !region.contains(&loc(after)){return None}
            let model=c.tcx.row_of(c.mir.source_info(issue).span.source_callsite()).0;
            let &(line,_)=rows.get(&model)?;
            Some((via.clone(),loan.kind,line,k,loan.region,issue,kill,after,bd.assigned_place()))
        }).collect();
        if seeds.is_empty(){return}
        let exits=calculate_borrows_out_of_scope_at_location(c.mir,&c.bwf.region_inference_context,&c.bwf.borrow_set);
        let Some(input)=c.bwf.input_facts.as_ref() else{return};
        let Some(table)=c.bwf.location_table.as_ref() else{return};
        let pol=std::cell::OnceCell::new();
        let mut seen=BTreeSet::new();
        for (via,kind,line,k,region,issue,kill,after,dest) in seeds{
            let points=&c.raw.regions[&region];
            let mut work=vec![after];
            let mut walk=BTreeSet::new();
            while let Some(x)=work.pop(){
                if !walk.insert(x) || !points.contains(&loc(x)) || x==issue{continue}
                for &y in c.next.get(&x).into_iter().flatten(){
                    if !c.real_edge(x,y) || c.mir[y.block].is_cleanup{continue}
                    if points.contains(&loc(y)){work.push(y);continue}
                    if !exits.get(&y).is_some_and(|v|v.contains(&BorrowIndex::from_usize(k))) ||
                        self.in_scope(k,x,false) || self.in_scope(k,y,false) || seen.contains(&(issue,x,y)){continue}
                    let related=out.iter().enumerate().filter_map(|(j,q)|{
                        if q.domain.witness!=MarkWitness::Edge(x,y) || q.capture.is_some(){return None}
                        let (id,other)=match &q.fact{
                            Fact::DirectLimit{holder,..}=>(&holder.id,None),
                            Fact::End{loan,possible:None,link:None,..}=>(&loan.source.id,loan.index),
                            _=>return None
                        };
                        let (rank,reason)=if id.local==via.id.local && via.id.contains(id){
                            (0,LocalEvidence::Same)
                        }else if id.local==dest.local && PlaceId::new(c.tcx,dest).contains(id){
                            (1,LocalEvidence::Receiver)
                        }else if let Some(at)=c.consumer(issue,dest).filter(|&site|
                            matches!(c.assignment(site),Some((lhs,Rvalue::Use(Operand::Move(input)))) if
                                *input==dest && lhs.as_local()==Some(id.local)) &&
                            c.run(site,kill).is_some()){
                            (1,LocalEvidence::Assigned{at})
                        }else{
                            // One of these two references actually carried
                            // the other's loan. Do not use row proximity.
                            use polonius_engine::{Algorithm,Output};
                            let other=other?;
                            let output=pol.get_or_init(||Output::compute(input,Algorithm::Naive,true));
                            let (related_at,_)=c.bwf.borrow_set.location_map().get_index(other)?;
                            let pair=[(id.local,k,*related_at),(via.id.local,other,issue)];
                            let (l,index,_)=pair.into_iter().find(|&(l,index,at)|{
                                let point=table.start_index(at);
                                input.use_of_var_derefs_origin.iter().any(|&(local,r)|local==l &&
                                    output.origin_contains_loan_at.get(&point).and_then(|m|m.get(&r))
                                        .is_some_and(|s|s.contains(&BorrowIndex::from_usize(index))))
                            })?;
                            (2,LocalEvidence::Carries{local:l.index(),loan:index})
                        };
                        Some((rank,j,reason))
                    }).min_by_key(|(rank,j,_)|(*rank,*j));
                    let Some((_,j,anchor))=related else{continue};
                    seen.insert((issue,x,y));
                    let proof=&mut out[j];
                    proof.execution.horizons.push(Horizon{via:via.clone(),kind,line,loan:k,region,
                        issue,killed:kill,before:x,after:y,anchor});
                }
            }
        }
    }
}

/// The old marker already has an independently bound domain. Reuse
/// its physical node only after layout has placed it. This is a new
/// sentence with its own proof, byte range and limit in both styles.
pub(in super::super) fn expand(proofs:&mut Vec<Proven>){
    let mut add=vec![];
    for p in proofs.iter_mut(){
        for end in p.execution.horizons.drain(..){
            let Horizon{region,issue,killed,before,after,loan,..}=end;
            if p.domain.witness!=MarkWitness::Edge(before,after) ||
                p.execution.poll.is_some() || p.capture.is_some(){continue}
            let evidence=format!("region {region} from {issue:?} out of scope on {before:?} -> {after:?} after loan {loan} killed at {killed:?}");
            add.push(Proven{
                // The edge and path are exactly those of the parent.
                // A while-let exit remains a loop exit on this sentence.
                execution:Execution{in_arm:p.execution.in_arm,
                    while_exit:p.execution.while_exit,while_pass:p.execution.while_pass,
                    ..Default::default()},last_read:None,contrast:None,both:None,approach:None,
                node:p.node,route:vec![],domain:p.domain.clone(),fact:Fact::RegionEnd{certificate:Box::new(end)},
                order:p.order,evidence,arm:p.arm,context:vec![Cut::At(issue),Cut::At(killed)],
                departure:None,cue:p.cue.clone(),expansion:None,capture:None,
            });
        }
    }
    proofs.extend(add);
}

impl Compiler<'_, '_> {
    // Re-establish this from rustc, without looking at classification
    // or scored rows. An existing release mark can still explain its
    // own change. Do not create a new mark for this compiler step.
    pub(super) fn omit_unrestricting_ends(&self,first:usize,out:&mut Vec<Proven>){
        let simple=|issue:&str,region:u32|{
            let Some(&(at,vid,_,LoanKind::Shared))=self.uses.refs.get(issue) else{return false};
            if region!=vid || self.bwf.borrow_set.location_map().contains_key(&at){return false}
            matches!(self.assignment(at),Some((_,Rvalue::Ref(_,BorrowKind::Shared,p))) if
                p.projection[..]==[ProjectionElem::Deref] &&
                matches!(self.mir.local_decls[p.local].ty.kind(),ty::Ref(_,_,m) if !m.is_mut()))
        };
        out.retain(|p|{
            if p.node<first || p.both.is_some() || p.contrast.is_some(){return true}
            let Fact::End{loan,secondary,guard_end:None,link,..}=&p.fact else{return true};
            if matches!(link,Some(EndLink::Signature{..}|EndLink::Shared{..})){return true}
            loan.index.is_some() || loan.kind!=LoanKind::Shared || !simple(&loan.issue,loan.region) ||
                secondary.as_ref().is_some_and(|s|s.site.index.is_some() ||
                    !simple(&format!("{:?}",s.site.at),s.region))
        });
    }
}
