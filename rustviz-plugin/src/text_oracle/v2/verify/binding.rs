//! Rebind printable witnesses after folding and protocol rewrites.
//! Start from rustc's operands (including implicit operations), not
//! the Site arena. Check the painter's separate column, samples and
//! occurrence tokens. A renderer-proposed bb, without the operation
//! that establishes the claim at that bb, cannot authorize text.
use super::*;
use rustc_middle::mir::visit::{PlaceContext, Visitor};
struct Uses<'tcx> {
    tcx: TyCtxt<'tcx>,
    places: BTreeMap<Location, Vec<PlaceId>>,
    refs: BTreeMap<String, (Location, u32, PlaceId, LoanKind)>,
    storage: BTreeSet<(Local, Location)>,
}
impl<'tcx> Visitor<'tcx> for Uses<'tcx> {
    fn visit_place(&mut self, p: &Place<'tcx>, _: PlaceContext, at: Location) {
        self.places
            .entry(at)
            .or_default()
            .push(PlaceId::new(self.tcx, *p));
    }
    fn visit_statement(&mut self, s: &Statement<'tcx>, at: Location) {
        if let StatementKind::StorageDead(local) = s.kind {
            self.storage.insert((local, at));
        }
        if let StatementKind::Assign(assign) = &s.kind {
            if let Rvalue::Ref(r, k, q) = assign.1 {
                if let ty::ReVar(v) = r.kind() {
                    let kind = match k {
                        BorrowKind::Shared => Some(LoanKind::Shared),
                        BorrowKind::Mut {
                            kind: MutBorrowKind::Default,
                        } if q.is_indirect() => Some(LoanKind::Mutable),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        self.refs.insert(
                            format!("{at:?}"),
                            (at, v.as_u32(), PlaceId::new(self.tcx, q), kind),
                        );
                    }
                }
            }
        }
        self.super_statement(s, at)
    }
}
impl Compiler<'_, '_> {
    pub(super) fn bind(
        &self,
        proofs: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
        gaps: &mut Vec<Value>,
    ) {
        let mut uses = Uses {
            refs: BTreeMap::new(),
            tcx: self.tcx,
            places: BTreeMap::new(),
            storage: BTreeSet::new(),
        };
        uses.visit_body(self.mir);
        let mut normal = BTreeMap::new();
        for (bb, block) in self.mir.basic_blocks.iter_enumerated() {
            if let TerminatorKind::Call {
                target: Some(next), ..
            } = block.terminator().kind
            {
                normal.insert(self.mir.terminator_loc(bb), next.start_location());
            }
        }
        proofs.retain(|p|{
            let n=nodes[p.node];
            let first=match &p.domain.witness{
                MarkWitness::Union(edges)=>edges.first().unwrap_or(&p.domain.witness),
                w=>w,
            };
            let (at,succ)=match first{
                MarkWitness::Edge(a,b)=>(*a,Some(*b)),
                MarkWitness::Point(c)=>(origin(*c),None),
                _=>return matches!(p.fact,Fact::Access{..}),
            };
            let present=|place:&PlaceId|uses.places.get(&at).is_some_and(|ps|ps.iter().any(|q|q==place));
            let loan_origin=|loan:&Loan|{
                if let Some(ref via)=loan.via{
                    if !matches!(self.assignment(via.issue),Some((_,Rvalue::Ref(_,BorrowKind::Shared,q)))
                        if PlaceId::new(self.tcx,*q)==loan.source.id && loan.issue==format!("{:?}",via.issue))
                        || !matches!(self.assignment(via.borrowed),Some((h,Rvalue::Ref(_,BorrowKind::Shared,q)))
                            if h.as_local()==Some(loan.source.id.local) && PlaceId::new(self.tcx,*q)==via.base.id){return false}
                }
                if let Some(k)=loan.index{
                    self.bwf.borrow_set.location_map().get_index(k).is_some_and(|(&bb,l)|
                        loan.issue==format!("{bb:?}") && loan.region==l.region().as_u32() &&
                        loan.source.id==PlaceId::new(self.tcx,l.borrowed_place()) &&
                        matches!((l.kind(),loan.kind),(BorrowKind::Shared,LoanKind::Shared) |
                            (BorrowKind::Mut{kind:MutBorrowKind::ClosureCapture},LoanKind::Unique) |
                            (BorrowKind::Mut{kind:MutBorrowKind::Default|MutBorrowKind::TwoPhaseBorrow},LoanKind::Mutable)))
                }else{
                    self.raw.regions.contains_key(&loan.region) &&
                        uses.refs.get(&loan.issue).is_some_and(|(issue,vid,source,kind)| *kind==loan.kind &&
                            *vid==loan.region && source==&loan.source.id && !self.bwf.borrow_set.location_map().contains_key(issue))
                }
            };
            let valid=match &p.fact{
                Fact::Output{source,..}=>p.route.first().is_some_and(|read|
                    uses.places.get(read).is_some_and(|ps|ps.contains(&source.id)) &&
                    self.assignment(at).is_some_and(|(root,_)|root.as_local()==Some(RETURN_PLACE))),
                Fact::StaticCopy{source,..}=>present(source),
                Fact::StorageEnd{place}=>uses.storage.contains(&(place.id.local,at)),
                Fact::Drop{place,..}=>matches!(self.term(at),Some(TerminatorKind::Drop{place:q,..})
                    if PlaceId::new(self.tcx,*q).contains(&place.id)),
                Fact::Move{source,..}|Fact::Copy{source,..}=>present(&source.id),
                Fact::Borrow{loan,..}|Fact::Reserve{loan,..}=>loan_origin(loan)&&present(&loan.source.id)&&loan.issue==format!("{at:?}"),
                Fact::End{loan,..}|Fact::Activate{loan,..}|Fact::HeldThrough{loan,..}=>loan_origin(loan),
                Fact::LastUse{holder,..}=>uses.places.get(&at).is_some_and(|ps|ps.iter().any(|q|holder.id.contains(q))),
                Fact::Result{..}|Fact::Relay{..}=>normal.get(&at).is_some_and(|&b|succ.is_none_or(|to|to==b)),
                Fact::Parameter{part:None,dest,..}=>at==START_BLOCK.start_location() &&
                    self.mir.args_iter().any(|l|dest.id.local==l),
                _=>true,
            };
            if !valid{
                gaps.push(json!({"node":p.node,"body":p.domain.body.def_index(),"reason":"compiler occurrence mismatch","witness":format!("{:?}",p.domain.witness),"fact":p.fact}));
                return false
            }
            if n.attribute("data-rv-kind")!=Some("dot")||p.capture.is_some(){return true}
            let local=n.attribute("data-rv-v2-local").and_then(|v|v.parse::<u32>().ok()).map(Local::from_u32);
            let subject=match &p.fact{
                Fact::Move{source,..}|Fact::Copy{source,..}|Fact::Output{source,..}=>&source.id,
                Fact::End{link:Some(EndLink::Shared{input,..}|EndLink::Signature{input,..}),..}=>&input.source.id,
                Fact::End{loan,..}|Fact::Reserve{loan,..}|Fact::Borrow{loan,..}=>loan.via.as_ref().map_or(&loan.source.id,|v|&v.base.id),
                Fact::Drop{place,temporary:false,..}|Fact::StorageEnd{place}=>&place.id,
                Fact::Drop{decision:DropDecision::Alongside{other,..},..}=>&other.id,
                Fact::Join{place,..}|Fact::FieldsMoved{place,..}=>&place.id,
                Fact::Store{dest,..}|Fact::WriteThrough{dest,..}=>&dest.id,
                _=>return true,
            };
            if local.is_some_and(|l|l!=subject.local){
                // A folded exit also carries the retiring participants
                // on that *same* selected edge. Rebind the printed
                // occurrence to the issue and both real endpoints.
                if let (Fact::End{loan,..},Some(to))=(&p.fact,succ){
                    if self.real_edge(at,to) && p.context.contains(&Cut::OnEdge(at,to)) &&
                        n.attribute("data-rv-effect").is_some_and(|tokens|{
                            let key=format!("BorrowEnd@{at:?}~{to:?}/loan");
                            tokens.split_whitespace().filter_map(|x|x.strip_prefix(&key))
                                .filter_map(|x|x.parse::<usize>().ok()).any(|k|loan.index.is_none_or(|i|i==k))
                        }){return true}
                }
                gaps.push(json!({"node":p.node,"body":p.domain.body.def_index(),"reason":"column mismatch","column":local.map(Local::as_u32),"witness":format!("{:?}",p.domain.witness),"fact":p.fact}));
                return false;
            }
            true
        });
    }
}

// A compiler local is the identity, even when two loops or two
// mutually exclusive arms use the same spelling. A depth suffix
// already separates lexical shadows. For duplicate display names
// require distinct sibling debug scopes or one identical HIR binding
// lowered more than once. A source line never disambiguates a name.
pub(super) fn separate(mir: &Body<'_>, locals: &[Local]) -> bool {
    let mut proven = Vec::new();
    for &l in locals {
        let decl = &mir.local_decls[l];
        let LocalInfo::User(BindingForm::Var(var)) = decl.local_info() else {
            return false;
        };
        let mut debug = mir.var_debug_info.iter().filter(|d| {
            matches!(d.value,
            VarDebugInfoContents::Place(p) if p.as_local()==Some(l))
        });
        let Some(d) = debug.next() else { return false };
        if debug.next().is_some() || d.source_info.span.is_dummy() {
            return false;
        }
        let mut scopes = Vec::new();
        let scope = d.source_info.scope;
        let mut current = Some(scope);
        while let Some(a) = current {
            scopes.push(a);
            current = mir.source_scopes[a].parent_scope;
        }
        let alias = (!var.pat_span.is_dummy()
            && !var.pat_span.from_expansion()
            && !d.source_info.span.from_expansion())
        .then_some((d.name, d.source_info.span, var.pat_span));
        proven.push((scope, scopes, alias));
    }
    proven.iter().enumerate().all(|(i, (a, anc, alias))| {
        proven[..i].iter().all(|(b, other, peer)| {
            (!anc.contains(b) && !other.contains(a)) || (alias.is_some() && alias == peer)
        })
    })
}
