//! Proofs for hoverable structure. Source positions locate a frame,
//! never establish its parameter types, uses or enclosing operation.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{def::DefKind,ExprKind,PatKind};
use roxmltree::Node;

pub(super) mod shadow;
mod preparation;

#[derive(Debug,PartialEq,Eq,Serialize)]
pub(in super::super) enum Inactive {
    CrossesArm,
    Outside,
    Skips(&'static str),
}

#[derive(Debug,PartialEq,Eq,Serialize)]
pub(in super::super) enum Label{
    GuardContinuation { release:usize, issue:String, arm:usize },
    Related{original:usize,reason:&'static str,explain:String,brief:String,
        #[serde(skip_serializing_if = "Option::is_none")]
        component: Option<(Named, String)>},
    Declaration{place:Named,hash:u64,site:shadow::Site,alias:Option<String>},
    Stop{line:usize},
    Iterator{hash:u64,slot:PlaceId},
    Static{hash:u64,slot:PlaceId,name:String,mutable:bool},
    Temporary{hash:u64,slot:PlaceId,ty:Option<String>},
    Holding{place:Named,ty:String,arm:Option<String>,start:usize,stop:usize},
    Preparing{place:Named,root:Named,first:usize,last:usize},
    PendingColumn{hash:u64,place:Named,root:Named,first:usize,last:usize},
    PendingTuple{hash:u64,slot:PlaceId,branch:u32,index:usize,first:usize,creation:usize,writes:Vec<(u32,u32)>},
    Waiting{hash:u64,root:Named,first:usize,last:usize,shadow:bool,crosses:bool},
    Arm{hash:u64,branch:u32,index:usize,subject:PlaceId,name:String,arm:String,gray:bool,
        #[serde(skip_serializing_if="Option::is_none")]
        inactive:Option<Inactive>},
    Column{hash:u64,place:Named,mutable:Option<bool>,arg:bool,bracket:bool,source:Option<Named>,permission:Option<Vec<String>>,shadow:Option<(Named,String,usize)>,
        #[serde(skip_serializing_if = "Option::is_none")]
        declaration:Option<shadow::Site>,
        #[serde(skip_serializing_if = "Option::is_none")]
        lender:Option<shadow::Site>},
    Function{hash:u64,name:String,line:usize},
    Frame{line:usize,argument_of:Option<String>},
    ClosureInput{line:usize,source:PlaceId,slot:usize,category:Category,unused:bool,unit:bool,released:Option<u32>},
}
impl Label{
    pub(in super::super) fn words(&self)->(String,String){
        let text=match self{
            Self::GuardContinuation{arm,..}=>{
                let arm=if *arm==0 {"first arm"} else {"arm"};
                format!("It continues into the {arm} if the guard succeeds.")
            }
            Self::Related{explain,brief,..}=>return (explain.clone(),brief.clone()),
            Self::Declaration{place,alias:Some(name),..} =>
                format!("In this guard, {name} refers to {}.",place.name),
            Self::Declaration{place, site, ..} => return (
                format!("{} was declared on {}.",place.name,site.location()),
                format!("{} from {}.",place.name,site.location())),
            Self::Stop{..}=>"This call panics. It never returns a value.".into(),
            Self::Iterator{..}=>"The temporary iterator used by the loop.".into(),
            Self::Static{name,mutable,..}=>format!("{name}, {} static", if *mutable{"mutable"}else{"immutable"}),
            Self::Temporary{ty,..}=>if let Some(t)=ty{format!("A temporary value of type {t}.")}else{"A temporary value with no variable name.".into()},
            Self::Holding{place,ty,arm,..}=>{
                let start=arm.as_ref().map_or(String::new(),|s|if s=="the loop exit" {"After the loop, ".into()}else{format!("In {s}, ")});
                let here=if arm.is_none(){" here"}else{""};
                let action=match place.ty{
                    Category::SharedRef=>"holds an immutable reference".into(),
                    Category::MutRef=>"holds a mutable reference".into(),
                    Category::Value if ty=="Option" || ty=="String" || ty=="Box" || ty=="Vec"=>format!("owns its {ty}"),
                    Category::Value=>format!("holds {}",templates::held_value(ty)),
                };
                format!("{start}{} {action}{here}.",place.name)
            }
            Self::Preparing{place,root,..}=>{
                if root==place{format!("{} has no value yet. Rust is still evaluating its initializer.",place.name)}
                else{format!("{} gets its value when Rust finishes constructing {}.",place.name,root.name)}
            }
            Self::Waiting{root,shadow,last,crosses,..}=>{
                // Crossing the end of an initializer determines where
                // scope begins. Only a shadow has an older namesake.
                let prefix=if *shadow {"The new "}else{""};
                let explanation=format!("{prefix}{} isn’t in scope until its let ends.",root.name);
                if *crosses {
                    return (explanation,format!("{} comes into scope after the let on L{last}.",root.name));
                }
                explanation
            }
            Self::PendingColumn{root,..}=>return (
                format!("The new {} isn’t in scope until its let ends.",root.name),
                format!("{} isn’t in scope yet.",root.name)),
            Self::PendingTuple{..}=>"This temporary hasn’t been created yet.".into(),
            Self::Function{name,..}=>name.clone(),
            Self::Arm{inactive:Some(Inactive::Skips(other)),..}=>format!("This path skips {other}."),
            Self::Arm{inactive:Some(Inactive::Outside),arm,..}=>format!("This line skips code outside {arm}."),
            Self::Arm{arm,name,..} if arm=="the loop exit"=>format!("This line tracks {name} after the loop."),
            Self::Arm{arm,name,..}=>format!("This line tracks {name} in {arm}."),
            Self::Column{place,mutable,arg,bracket,source,shadow,permission,declaration,lender,..}=>{
                let mut name=place.name.clone();
                if let Some(site)=declaration.as_ref().filter(|site|!site.inline){
                    name=format!("{name} on {}",site.location());
                }
                if *bracket{
                    let kind=if place.ty==Category::MutRef{"a mutable"}else{"an immutable"};
                    let origin=source.as_ref().map(|p|lender.as_ref()
                        .map_or_else(||p.name.clone(),|site|site.qualified(&p.name)));
                    let target=origin.as_ref().map_or(String::new(),|who|format!(" to {who}"));
                    if let (Some(_),Some(origin))=(permission,origin){
                        let how=if place.ty==Category::MutRef{"read and change"}else{"read"};
                        format!("{name} is {kind} reference{target}. You can {how} {origin} through {name}.")
                    }else{format!("{name} is {kind} reference{target}.")}
                }else if let Some(m)=mutable{
                    let mode=if *m{"mutable"}else{"immutable"};
                    let role=if *arg{" parameter"}else{""};
                    if let Some((prev,raw,line))=shadow{
                        if place.ty==Category::MutRef {
                            let at=if declaration.is_some(){String::new()}else{format!(" on L{line}")};
                            let can=if *m{"can"}else{"can’t"};
                            return (format!("{name} shadows {}{at}. The new {raw} holds a mutable reference. You can change the value through {name}. You {can} reassign {name}.",prev.name),
                                format!("{name} shadows {}{at}. You can change the value through {name}, a mutable reference. You {can} reassign {name}.",prev.name))
                        }
                        if let Some(site)=declaration{
                            let ty=site.distinct_type.as_ref().map_or(String::new(),|t|format!(" of type {t}"));
                            let text=format!("{name} shadows {}. It’s a new {mode} variable named {raw}{ty}.",prev.name);
                            return (text.clone(),text)
                        }
                        format!("{name} shadows {}. It’s a new {mode}{role} variable named {raw}, declared on line {line}.",prev.name)
                    }else if declaration.is_some() && place.ty==Category::MutRef{
                        let can=if *m{"can"}else{"can’t"};
                        let start=if *arg{"Parameter "}else{""};
                        let label=&place.name;
                        return (format!("{start}{name} holds a mutable reference. You can change the value through {label}. You {can} reassign {label}."),
                            format!("{start}{name} holds a mutable reference. You can change the value through it. You {can} reassign {label}."))
                    }else if !*m && place.ty==Category::MutRef{
                        return (format!("{name}, a mutable reference{role}. You can’t reassign {name}."),
                            format!("{name}, a mutable reference{role}. No reassignment."))
                    }else if declaration.is_some() && *arg{format!("Parameter {name} is {mode}.")}
                    else if declaration.is_some(){format!("{name} is {mode}.")}
                    else{format!("{name}, {mode}{role}")}
                }else if declaration.is_some(){format!("{name} is a field.")}
                else{format!("{name}, field")}
            }
            Self::Frame{line,argument_of}=>match argument_of{
                Some(name)=>format!("Body of the closure passed to {name}."),
                None=>format!("Body of the closure on line {line}."),
            },
            Self::ClosureInput{slot,unit:true,..}=>format!("The closure receives () as argument {slot}."),
            Self::ClosureInput{slot,category,unused,released,..}=>{
                let value=match category{
                    Category::SharedRef=>"an immutable reference",
                    Category::MutRef=>"a mutable reference",
                    Category::Value=>"a value",
                };
                let end=if *unused{" The closure never uses this reference."}else if released.is_some(){" Rust drops the argument as the closure exits."}else{""};
                format!("The closure receives {value} as argument {slot}. The _ pattern binds no name.{end}")
            }
        };
        (text.clone(),text)
    }
}

pub(super) fn caption(base:&Domain,node:usize,label:Label,at:Location)->Proven{
    let mut domain=base.clone();
    domain.mark=MarkRef::Operand(at);
    domain.witness=MarkWitness::Point(Cut::Before(at));
    Proven{
        execution:Default::default(),node,domain,context:vec![Cut::Before(at)],route:vec![],
        evidence:format!("rustc {:?} at {at:?}",label),fact:Fact::Caption{label},arm:None,cue:None,
        order:(0,0,0),both:None,expansion:None,capture:None,departure:None,
        last_read:None,approach:None,contrast:None,
    }
}

impl Compiler<'_, '_>{
    pub(super) fn frame_captions(&mut self,w:&Unplaced,nodes:&[Node<'_, '_>],rows:&marks::Rows,out:&mut Vec<Proven>){
        let def=self.mir.source.def_id();
        if self.tcx.def_kind(def)!=DefKind::Closure || self.tcx.is_coroutine(def){return}
        let id=def.expect_local();
        let hir=self.tcx.hir_body_owned_by(id);
        let closure=self.tcx.local_def_id_to_hir_id(id);
        let span=self.tcx.def_span(id);
        if span.from_expansion(){return}
        let row=self.tcx.row_of(span).0;
        let Some(&(line,_))=rows.get(&row) else{return};
        let body=match hir.value.kind{
            ExprKind::Block(b,_)=>b.stmts.first().map(|s|s.span).or(b.expr.map(|e|e.span)),
            _=>Some(hir.value.span),
        };
        let first=if hir.params.is_empty(){body.map_or(row,|s|row.max(self.tcx.row_of(s.source_callsite()).0))}else{row};
        let last=self.tcx.end_row_of(hir.value.span.source_callsite()).0.max(first);
        let Some((_,&(top,_)))=rows.range(first..=last).next() else{return};
        let mut found=nodes.iter().enumerate().filter(|(_,n)|{
            if n.attribute("data-rv-kind")!=Some("closure_frame"){return false}
            let Some(begin)=n.attribute("data-rv-line").and_then(|x|x.parse::<usize>().ok()) else{return false};
            let end=n.attribute("data-rv-line-end").and_then(|x|x.parse().ok()).unwrap_or(begin);
            (begin..=end).contains(&top)
        });
        let Some((node,_))=found.next() else{return};
        if found.next().is_some(){return}
        let at=START_BLOCK.start_location();
        let argument_of=self.tcx.hir_parent_iter(closure).next().and_then(|(_,n)|{
            let rustc_hir::Node::Expr(e)=n else{return None};
            match e.kind{
                ExprKind::MethodCall(seg,_,args,_) if args.iter().any(|a|a.hir_id==closure)=>Some(seg.ident.to_string()),
                ExprKind::Call(f,args) if args.iter().any(|a|a.hir_id==closure)=>{
                    let ExprKind::Path(rustc_hir::QPath::Resolved(_,path))=f.kind else{return None};
                    Some(path.segments.last()?.ident.to_string())
                }
                _=>None,
            }
        });
        out.push(caption(&w.base,node,Label::Frame{line,argument_of},at));
        if self.mir.arg_count!=hir.params.len()+1{return}
        for (index,p) in hir.params.iter().enumerate(){
            let unit=matches!(p.pat.kind,PatKind::Tuple([],rest) if rest.as_opt_usize().is_none());
            if (!unit && !matches!(p.pat.kind,PatKind::Wild)) || p.pat.span.from_expansion(){continue}
            let l=Local::from_usize(index+2);
            let decl=&self.mir.local_decls[l];
            if decl.source_info.span.source_callsite()!=p.pat.span.source_callsite(){continue}
            let category=self.category(decl.ty);
            self.live.seek_after_primary_effect(at);
            let unused=decl.ty.is_ref() && !self.live.get().contains(l) &&
                !self.uses.touches.contains_key(&l);
            // A wildcard doesn't move the argument. Check both MIR
            // stages before describing destruction of its original value.
            let released=(!unit && category==Category::Value &&
                self.uses.touches.get(&l).is_some_and(|uses|uses.len()==1 &&
                    uses.contains(&self.mir.terminator_loc(START_BLOCK))))
                .then(||self.wild_drop(l)).flatten();
            out.push(caption(&w.base,node,Label::ClosureInput{line,source:PlaceId::local(l),
                slot:index+1,category,unused,unit,released},at));
        }
    }
}

impl Compiler<'_, '_>{
    fn wild_drop(&self,l:Local)->Option<u32>{
        let at=self.mir.terminator_loc(START_BLOCK);
        let TerminatorKind::Drop{place,target,replace:false,..}=self.term(at)? else{return None};
        if place.as_local()!=Some(l) || !self.mir[*target].statements.is_empty() ||
            !matches!(self.mir[*target].terminator().kind,TerminatorKind::Return){return None}
        runtime::Replay::new(self)?.replacement_block(at,*place)
    }

    pub(super) fn check_caption(&self,label:&Label,at:Location,node:Option<Node<'_, '_>>,extra:&marks::Extra<'_>)->bool{
        let Some(n)=node else{return false};
        match label{
            Label::Stop{line}=>return self.stop_label(n,extra)==Some((*line,at)),
            Label::Iterator{hash,slot}|Label::Temporary{hash,slot,..}|Label::Static{hash,slot,..}=>return at==START_BLOCK.start_location() && n.attribute("data-rv-kind")==Some("header")
                && n.attribute("data-hash").and_then(|x|x.parse().ok())==Some(*hash) &&
                extra.columns.get(hash).is_some_and(|(b,ps)|*b==self.mir.source.def_id().index.as_u32() && ps.contains(slot))
                && self.column_label(n,*hash,slot,false).as_ref()==Some(label),
            Label::Preparing{root,..}=>return at==START_BLOCK.start_location() &&
                self.preparing(n,root.id.local,extra).as_ref()==Some(label),
            Label::PendingColumn{..}=>return at==START_BLOCK.start_location() &&
                self.pending_column(n,extra).as_ref()==Some(label),
            Label::Waiting{..}=>return at==START_BLOCK.start_location() &&
                self.waiting_caption(n,extra).or_else(||self.staged_wait(n,extra)).as_ref()==Some(label),
            Label::PendingTuple{..}=>return at==START_BLOCK.start_location() &&
                self.staged_wait(n,extra).as_ref()==Some(label),
            Label::Arm{hash,..}=>return at==START_BLOCK.start_location() &&
                self.arm_caption(n,*hash,extra).as_ref()==Some(label),
            Label::Column{place,hash,bracket,..}=>{
                return at==START_BLOCK.start_location() &&
                    n.attribute("data-rv-kind")==Some(if *bracket{"bracket"}else{"header"}) &&
                    n.attribute("data-hash").and_then(|x|x.parse().ok())==Some(*hash) &&
                    extra.columns.get(hash).is_some_and(|(id,places)|
                        *id==self.mir.source.def_id().index.as_u32() && places.contains(&place.id)) &&
                    self.column_label(n,*hash,&place.id,*bracket).as_ref()==Some(label)
            },
            Label::Function{hash,line,name}=>{
                return n.attribute("data-rv-kind")==Some("fn") && n.attribute("data-hash").and_then(|x|x.parse().ok())==Some(*hash)
                    && n.attribute("data-rv-line").and_then(|x|x.parse().ok())==Some(*line)
                    && self.function_label(at,n,*hash,*line,extra).as_ref()==Some(label) && !name.is_empty()
            }
            _=>{}
        }
        let def=self.mir.source.def_id();
        if at!=START_BLOCK.start_location() || n.attribute("data-rv-kind")!=Some("closure_frame") ||
            !self.mir.args_iter().next().is_some_and(|l|matches!(self.mir.local_decls[l].ty.peel_refs().kind(),
                ty::Closure(d,_) if *d==def)){return false}
        match label{
            Label::PendingTuple{..}=>false,
            Label::Declaration{..}|Label::Stop{..}|Label::Static{..}|Label::Iterator{..}|Label::Temporary{..}|Label::Holding{..}|Label::Preparing{..}|Label::PendingColumn{..}|Label::Waiting{..}|Label::Related{..}|Label::Function{..}|Label::Column{..}|Label::Arm{..}=>false,
            // Only constructed from a checked loan and all its guard outcomes.
            Label::GuardContinuation{..}=>false,
            Label::Frame{..}=>self.tcx.def_kind(def)==DefKind::Closure,
            Label::ClosureInput{source,slot,category,unused,unit,released,..}=>{
                let l=source.local;
                let h=self.tcx.hir_body_owned_by(def.expect_local());
                *slot>0 && l.index()==slot+1 && source.projection.is_empty()
                && self.mir.args_iter().nth(*slot)==Some(l)
                && h.params.get(slot-1).is_some_and(|p| if *unit{
                    self.mir.local_decls[l].ty.is_unit() && matches!(p.pat.kind,PatKind::Tuple([],rest) if rest.as_opt_usize().is_none())
                }else{matches!(p.pat.kind,PatKind::Wild)})
                && self.category(self.mir.local_decls[l].ty)==*category
                && released.is_none_or(|bb|!*unit && *category==Category::Value &&
                    self.bwf.location_table.as_ref().zip(self.bwf.input_facts.as_ref()).is_some_and(|(t,f)|
                        !f.var_used_at.iter().any(|&(arg,_)|arg==l) &&
                        !f.var_defined_at.iter().any(|&(arg,_)|arg==l) &&
                        f.var_dropped_at.iter().any(|&(arg,k)|arg==l && t.to_location(k)==self.mir.terminator_loc(START_BLOCK))) &&
                    self.wild_drop(l)==Some(bb))
                && (!unused || (*category!=Category::Value && self.bwf.input_facts.as_ref().is_some_and(|facts|
                    !facts.var_used_at.iter().any(|&(arg,_)|arg==l))))
            }
        }
    }
}

impl Compiler<'_, '_>{
    // The leg handle identifies a HIR decision and an arm ordinal.
    // Resolve both against rustc before describing the drawing. The
    // lane's colour never certifies ownership, liveness or a permission.
    fn arm_caption(&self,n:Node<'_, '_>,hash:u64,extra:&marks::Extra<'_>)->Option<Label>{
        if n.attribute("data-rv-kind")!=Some("branch_line") ||
            n.attribute("data-hash")?.parse::<u64>().ok()?!=hash{return None}
        let (body,places)=extra.columns.get(&hash)?;
        let def=self.mir.source.def_id();
        if *body!=def.index.as_u32(){return None}
        let token=n.attribute("data-rv-mark")?;
        let get=|key:&str|token.split(';').find_map(|s|s.strip_prefix(key));
        if get("b=")?.parse::<u32>().ok()?!=*body || get("h=")?.parse::<u64>().ok()?!=hash{return None}
        let leg=get("g=")?.rsplit('/').next()?;
        let (branch,index)=leg.split_once('.')?;
        let branch=branch.parse::<u32>().ok()?;
        let index=index.parse::<usize>().ok()?;
        let owner=self.tcx.local_def_id_to_hir_id(def.expect_local()).owner;
        let nodes=&self.tcx.hir_owner_nodes(owner).nodes;
        if branch as usize>=nodes.len(){return None}
        let node=nodes.get(rustc_hir::ItemLocalId::from_u32(branch))?.node;
        let gray=n.attribute("data-rv-state")?.ends_with("_gray");
        if gray!= (get("i=").is_some() || n.attribute("data-rv-rule")==Some("inactive_arm")){return None}
        let arm=self.leg_name(node,index)?;
        // The handle identifies the *selected* leg. Its inactive
        // stretch can cross one or more *other* arms. Name the
        // skipped block only if the compiler supplies that complement.
        let inactive=if gray {
            let a=get("r=")?.parse::<usize>().ok()?;
            let z=get("e=")?.parse::<usize>().ok()?;
            if extra.rows.get(&a)?.0!=n.attribute("data-rv-line")?.parse::<usize>().ok()? ||
                extra.rows.get(&z)?.0!=n.attribute("data-rv-line-end")?.parse::<usize>().ok()? {return None}
            // A join between two strokes has both handles. Its far
            // end can already be inside the selected arm, even when
            // the first stroke only spans the skipped code.
            let mut extent = self.inactive_extent(node,index,a,z,arm=="the assertion")?;
            if matches!(n.attribute("data-rv-part"), Some("bevel1" | "bevel2")) {
                for part in token.split_ascii_whitespace().skip(1) {
                    let field = |key: &str| part.split(';').find_map(|s|s.strip_prefix(key));
                    if field("k=") != Some("stroke")
                        || ["b=", "h=", "g="].iter().any(|k|field(k) != get(k)) {
                        continue;
                    }
                    let x = field("r=")?.parse::<usize>().ok()?;
                    let y = field("e=")?.parse::<usize>().ok()?;
                    if (x == z || y == a) && x < y
                        && self.inactive_extent(node,index,x,y,arm=="the assertion")? == Inactive::CrossesArm
                    {
                        extent = Inactive::CrossesArm;
                    }
                }
            }
            Some(extent)
        }else{
            None
        };
        for id in places{
            let Some(Label::Column{place,..})=self.column_label(n,hash,id,false) else{continue};
            return Some(Label::Arm{hash,branch,index,subject:id.clone(),name:place.name,arm,gray,inactive})
        }
        None
    }

    // The dashed interval can include the selected arm itself, for
    // instance an entire arm containing only a continue. In that case
    // identify the lane without claiming the interval lies outside it.
    fn inactive_extent(&self,node:rustc_hir::Node<'_>,i:usize,a:usize,z:usize,assertion:bool)->Option<Inactive>{
        use rustc_hir::{Node as H,LoopSource};
        let (body,other)=match node {
            H::Expr(e)=>match e.kind {
                ExprKind::Match(_,arms,_) => (arms.get(i)?.body.span,None),
                ExprKind::If(_,yes,no) if i==0 => (yes.span,no.map(|e|match e.kind {
                    ExprKind::If(..) => "the else if test and its branches",
                    _ => "the else branch",
                })),
                ExprKind::If(_,_,no) => (no.map_or(e.span.shrink_to_hi(),|q|q.span),Some("the if body")),
                ExprKind::Loop(block,_,LoopSource::While,_) if i==0 => {
                    let ExprKind::If(_,yes,_) = block.expr?.kind else {return None};
                    (yes.span,None)
                },
                ExprKind::Loop(_,_,LoopSource::While,_) => (e.span.shrink_to_hi(),Some("the loop body")),
                ExprKind::Binary(_,_,rhs) if i==0 => (rhs.span,None),
                ExprKind::Binary(..) => (e.span.shrink_to_hi(),Some("the right operand")),
                _=>return None,
            },
            H::LetStmt(l) if i==0 => (l.els?.span,None),
            H::LetStmt(l) => (l.span.shrink_to_hi(),Some("the else branch")),
            _=>return None,
        };
        let body=body.source_callsite();
        Some(if a<self.tcx.end_row_of(body).0 && z>self.tcx.row_of(body).0 {
            Inactive::CrossesArm
        }else if let Some(skipped)=other.filter(|_|!assertion) {
            Inactive::Skips(skipped)
        }else{
            Inactive::Outside
        })
    }

    pub(super) fn leg_name(&self,node:rustc_hir::Node<'_>,index:usize)->Option<String>{
        let arm=match node{
            rustc_hir::Node::Expr(e)=>match e.kind{
                ExprKind::Match(_,arms,rustc_hir::MatchSource::Normal)=>{
                    let a=arms.get(index)?;
                    let label=|q:&rustc_hir::Arm<'_>|->Option<String>{
                        if q.pat.span.from_expansion(){return None}
                        let source=self.tcx.sess.source_map();
                        let mut pat=source.span_to_snippet(q.pat.span).ok()?;
                        if let Some(guard)=q.guard{
                            if guard.span.from_expansion() || !e.span.contains(guard.span){return None}
                            pat.push_str(" if ");
                            pat.push_str(&source.span_to_snippet(guard.span).ok()?);
                        }
                        Some(pat)
                    };
                    if let Some(pat)=label(a).filter(|s|s.len()<=30 && s.split_whitespace().count()<=8 &&
                        !s.contains(['&','\n','"']) && arms.iter().filter(|q|label(q).as_ref()==Some(s)).count()==1){
                        format!("the {pat} arm")
                    }else{format!("match arm {}",index+1)}
                },
                ExprKind::If(_,_,_) if index<=1 && e.span.macro_backtrace().any(|frame|
                    frame.macro_def_id.is_some_and(|id|["assert_macro","assert_eq_macro","assert_ne_macro",
                    "debug_assert_macro","debug_assert_eq_macro","debug_assert_ne_macro"].iter().any(|name|
                    self.tcx.is_diagnostic_item(rustc_span::Symbol::intern(name),id))))=>"the assertion".into(),
                ExprKind::If(_,_,_) if index==0=>{
                    // The inner then leg selects the else-if body. The
                    // outer false edge alone also admits every later arm.
                    if matches!(self.tcx.hir_parent_iter(e.hir_id).next(),
                        Some((_,rustc_hir::Node::Expr(parent))) if matches!(parent.kind,
                            ExprKind::If(_,_,Some(no)) if no.hir_id==e.hir_id)) {
                        "the else if branch".into()
                    }else{"the if branch".into()}
                },
                ExprKind::If(_,_,Some(no)) if index==1 && matches!(no.kind,ExprKind::If(..))=>
                    "the rest of the if chain".into(),
                ExprKind::If(_,_,Some(_)) if index==1=>"the else branch".into(),
                ExprKind::If(_,_,None) if index==1=>"the path that skips the if body".into(),
                ExprKind::Loop(_,_,rustc_hir::LoopSource::While,_) if index==0=>"the loop body".into(),
                ExprKind::Loop(_,_,rustc_hir::LoopSource::While,_) if index==1=>"the loop exit".into(),
                ExprKind::Binary(op,..) if matches!(op.node,rustc_hir::BinOpKind::And|rustc_hir::BinOpKind::Or) && index<=1=>
                    if index==0{"the path that evaluates the right operand".into()}else{"the short-circuit path".into()},
                _=>return None,
            },
            rustc_hir::Node::LetStmt(s) if s.els.is_some() && index<2=>
                if index==0{"the else branch".into()}else{"the successful match".into()},
            _=>return None,
        };
        Some(arm)
    }

    pub(super) fn column_label(&self,n:Node<'_, '_>,hash:u64,id:&PlaceId,bracket:bool)->Option<Label>{
        let q=state::State::product_place(self,id)?;
        let printed=n.attribute("data-rv-var")?;
        if !bracket && q.as_local()==Some(RETURN_PLACE) && n.attribute("data-rv-kind")==Some("header") {
            let (place,mutable,_)=self.static_destination()?;
            let suffix=format!("@b{}_p",self.mir.source.def_id().index.as_u32());
            if n.text()!=Some(&place.name) || !(printed==place.name ||
                printed.rsplit_once(&suffix).is_some_and(|(s,i)|s==place.name && i.parse::<usize>().is_ok())){
                return None
            }
            return Some(Label::Static{hash,slot:id.clone(),name:place.name,mutable})
        }
        if printed=="(temporary)" && n.attribute("data-rv-kind")==Some("header") &&
            id.projection.is_empty() && self.iterators.contains(&id.local){
            return Some(Label::Iterator{hash,slot:id.clone()})
        }
        if printed.starts_with("(temporary") && n.attribute("data-rv-kind")==Some("header") &&
            self.mir.local_kind(id.local)==rustc_middle::mir::LocalKind::Temp && !self.mir.local_decls[id.local].is_user_variable() &&
            !self.names.contains_key(&id.local) && self.definitions.contains_key(&id.local){
            let ty=if matches!(q.ty(self.mir,self.tcx).ty.kind(),ty::Bool|ty::Char|ty::Int(_)|ty::Uint(_)|ty::Float(_)){self.value_label(q)}else{None};
            return Some(Label::Temporary{hash,slot:id.clone(),ty})
        }
        let place=self.named(q)?;
        let body=self.mir.source.def_id().index.as_u32();
        let suffix=format!("@b{body}_p");
        let display=printed.rsplit_once(&suffix).filter(|(_,d)|d.parse::<u32>().is_ok())
            .map_or(printed,|(name,_)|name);
        let physical=printed.split_once("@b").and_then(|(x,v)|{
            let (b,s)=v.split_once("_p")?;
            let (l,field)=s.split_once('.')?;
            (b.parse::<u32>().ok()?==body && l.parse::<u32>().is_ok()).then(||format!("{x}.{field}"))
        });
        let column=self.column_text(q,&place)?;
        if physical.as_deref().unwrap_or(display)!=column || (n.attribute("data-rv-kind")==Some("header") && n.text()!=Some(column.as_str())){return None}
        let place=self.branch_column(n,q,place)?;
        let decl=&self.mir.local_decls[id.local];
        let arg=self.mir.args_iter().any(|a|a==id.local);
        let mutable=if id.projection.is_empty(){
            if self.mir.is_custom_mir(){
                let h=self.tcx.hir_body_owned_by(self.mir.source.def_id().expect_local());
                let PatKind::Binding(m,_,ident,None)=h.params.get(id.local.index().checked_sub(1)?)?.pat.kind else{return None};
                if ident.span!=decl.source_info.span || ident.name.as_str()!=place.name{return None}
                Some(m.1.is_mut())
            }else if let Some(binding)=self.declaration(id.local){Some(binding.mutable)}
            else if decl.is_user_variable() && !decl.is_ref_for_guard(){Some(decl.mutability.is_mut())}
            else{return None}
        }else{None};
        if bracket && place.ty==Category::Value{return None}
        let source=(||{
            if !bracket || arg || !id.projection.is_empty(){return None}
            if mutable? && !self.fixed_holder(id.local){return None}
            let &[at]=self.definitions.get(&id.local)?.as_slice() else{return None};
            let (dest,Rvalue::Ref(_,_,src))=self.assignment(at)? else{return None};
            if dest.as_local()!=Some(id.local) || !src.projection.is_empty(){return None}
            self.named(*src)
        })();
        let shadow=if !bracket && id.projection.is_empty(){self.header_shadow(id.local)}else{None};
        let declaration=if bracket || n.attribute("data-rv-kind")==Some("header"){self.column_site(id.local)}else{None};
        // Keep the exact typed source intact for the permission check.
        let lender=source.as_ref().and_then(|p|self.column_site(p.id.local)).filter(|site|!site.inline);
        Some(Label::Column{hash,place,mutable,arg,bracket,source,permission:None,shadow,declaration,lender})
    }

    fn function_label(&self,at:Location,n:Node<'_, '_>,hash:u64,line:usize,extra:&marks::Extra<'_>)->Option<Label>{
        let span=self.mir.source_info(at).span;
        let row=self.tcx.row_of(span.source_callsite()).0;
        if extra.rows.get(&row)?.0!=line{return None}
        let endpoints=[n.attribute("data-rv-var"),n.attribute("data-rv-to")];
        if n.attribute("data-rv-event")==Some("copy") && matches!(endpoints[1],Some("index"|"index_mut")){
            self.index_glyph_input(n,at)?;
        }
        let names=extra.tokens.0.get(&line);
        let linked=|name:&str|names.is_some_and(|xs|xs.iter().any(|(s,h)|*h==hash as usize && s==name));
        let label=|name:String|Some(Label::Function{hash,name,line});
        if let Some(exp)=span.macro_backtrace().last(){
            if let rustc_span::hygiene::ExpnKind::Macro(_,name)=exp.kind{
                let token=format!("{name}!");
                if endpoints.contains(&Some(&token)) && extra.tokens.0.values().flatten()
                    .any(|(s,h)|*h==hash as usize && s==&token){return label(token)}
            }
        }
        let matching=|op:&str|endpoints.contains(&Some(op)) && linked(op);
        if let Some((_,Rvalue::BinaryOp(op,_)))=self.assignment(at){
            let token=match op{
                BinOp::Add|BinOp::AddWithOverflow=>"+",BinOp::Sub|BinOp::SubWithOverflow=>"-",
                BinOp::Mul|BinOp::MulWithOverflow=>"*",BinOp::Div=>"/",BinOp::Rem=>"%",
                BinOp::Eq=>"==",BinOp::Ne=>"!=",BinOp::Lt=>"<",BinOp::Le=>"<=",BinOp::Gt=>">",BinOp::Ge=>">=",
                _=>return None,
            };
            if matching(token){return label(token.to_owned())}
        }
        let TerminatorKind::Call{func,..}=self.term(at)? else{return None};
        let callee=self.callee(at,func)?;
        if endpoints.contains(&Some(callee.as_str())) &&
            (self.invocation_kind(at,func).is_some() || self.mir.is_custom_mir()){return label(callee)}
        if let Some((def,_))=func.const_fn_def(){
            if let Some(trait_id)=self.tcx.trait_of_assoc(def){
                for (item,name) in [(rustc_hir::LangItem::Add,"+"),(rustc_hir::LangItem::Index,"index"),
                                    (rustc_hir::LangItem::IndexMut,"index_mut")]{
                    if endpoints.contains(&Some(name)) && self.tcx.is_lang_item(trait_id,item){
                        return label(self.operator_expression(at).unwrap_or_else(||name.to_owned()))
                    }
                }
            }
        }
        let (name,_)=names?.iter().find(|(name,h)|*h==hash as usize && !name.is_empty() &&
            endpoints.contains(&Some(name.as_str())) && (name==&callee || name.rsplit("::").next()==Some(callee.as_str())))?;
        label(name.clone())
    }

    // The prep stroke sits inside a let initializer, before the new
    // binding enters scope. Use the HIR extent, not the painted state.
    fn preparing(&self,n:Node<'_, '_>,l:Local,extra:&marks::Extra<'_>)->Option<Label>{
        let decl=&self.mir.local_decls[l];
        if !decl.is_user_variable() || self.mir.args_iter().any(|arg|arg==l){return None}
        let id=decl.source_info.scope.lint_root(&self.mir.source_scopes)?;
        let rustc_hir::Node::Pat(p)=self.tcx.hir_node(id) else{return None};
        let PatKind::Binding(_,key,ident,None)=p.kind else{return None};
        if key!=id || p.span.from_expansion() || !decl.source_info.span.contains(ident.span) || self.raw.mir.names.get(&l.as_u32())?.as_str()!=ident.name.as_str(){return None}
        let (_,rustc_hir::Node::LetStmt(s))=self.tcx.hir_parent_iter(id).next()? else{return None};
        if s.pat.hir_id!=id || s.els.is_some() || s.span.from_expansion(){return None}
        let init=s.init?.span.source_callsite();
        let first=extra.rows.get(&self.tcx.row_of(s.span).0)?.0;
        let last=extra.rows.get(&self.tcx.end_row_of(init).0)?.0;
        let top=n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let end=n.attribute("data-rv-line-end").and_then(|x|x.parse::<usize>().ok()).unwrap_or(top);
        if top<first || top>=last || end>last || !self.definitions.contains_key(&l){return None}
        let root=self.named(Place::from(l))?;
        let name=n.attribute("data-rv-label").or_else(||n.attribute("data-rv-var"))?;
        let body=self.mir.source.def_id().index.as_u32();
        let mut found=extra.columns.iter().filter(|(_, (b,_))|*b==body).flat_map(|(_,(_,xs))|xs.iter())
            .filter(|q|q.local==l).filter_map(|id|{
                let q=state::State::product_place(self,id)?;
                let place=self.named(q)?;
                (self.column_text(q,&place)?==name).then_some(place)
            });
        let place=found.next()?;
        if found.next().is_some() || (!place.id.projection.is_empty() && !matches!(s.init?.kind,ExprKind::Struct(..)|ExprKind::Tup(..))){return None}
        Some(Label::Preparing{place,root,first,last})
    }

    fn stop_label(&self,n:Node<'_, '_>,extra:&marks::Extra<'_>)->Option<(usize,Location)>{
        if n.attribute("data-rv-kind")!=Some("stop_bar"){return None}
        let body=self.mir.source.def_id().index.as_u32();
        if !n.attribute("data-rv-mark")?.split(';').any(|s|s==format!("b={body}")){return None}
        let line=n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let mut calls=self.uses.calls.iter().copied().filter(|&at|{
            if !self.reachable.contains(&at) || self.mir[at.block].is_cleanup || !classify::panic_action(self.tcx,self.mir,at){return false}
            let span=self.mir.source_info(at).span.source_callsite();
            extra.rows.get(&self.tcx.row_of(span).0).is_some_and(|&(l,_)|l==line)
        });
        let at=calls.next()?;
        calls.next().is_none().then_some((line,at))
    }

    pub(super) fn surface_captions(&self,w:&Unplaced,nodes:&[Node<'_, '_>],extra:&marks::Extra<'_>,requests:&[Request],out:&mut Vec<Proven>){
        let body=self.mir.source.def_id().index.as_u32();
        let placed=out.iter().map(|p|p.node).collect::<BTreeSet<_>>();
        let mut calls=BTreeMap::<usize,Vec<Location>>::new();
        self.column_names(w,nodes,extra,out);
        for &at in &self.reachable{
            if !self.uses.calls.contains(&at) && !matches!(self.assignment(at),Some((_,Rvalue::BinaryOp(..))))
                && !self.mir.source_info(at).span.from_expansion(){continue}
            if self.mir[at.block].is_cleanup{continue}
            let row=self.tcx.row_of(self.mir.source_info(at).span.source_callsite()).0;
            if let Some(&(line,_))=extra.rows.get(&row){calls.entry(line).or_default().push(at)}
        }
        for (i,&n) in nodes.iter().enumerate(){
            if !placed.contains(&i){
                if let Some(label)=self.waiting_caption(n,extra){
                    out.push(caption(&w.base,i,label,START_BLOCK.start_location()));
                    continue
                }
                if let Some((line,at))=self.stop_label(n,extra){
                    out.push(caption(&w.base,i,Label::Stop{line},at));
                    continue
                }
            }
            if !placed.contains(&i) && (n.attribute("data-rv-prep")==Some("true") ||
                n.attribute("data-rv-event")==Some("field_prepared") &&
                n.attribute("data-rv-mark").is_some_and(|m|m.split(';').any(|s|s==format!("b={body}")))){
                let label=self.names.keys().filter_map(|&l|self.preparing(n,l,extra)).collect::<Vec<_>>();
                if label.len()==1{out.push(caption(&w.base,i,label.into_iter().next().unwrap(),START_BLOCK.start_location()))}
                else if label.is_empty(){
                    if let Some(label)=self.pending_column(n,extra).or_else(||self.staged_wait(n,extra)){
                        out.push(caption(&w.base,i,label,START_BLOCK.start_location()))
                    }
                }
                continue
            }
            let Some(hash)=n.attribute("data-hash").and_then(|s|s.parse::<u64>().ok()) else{continue};
            match n.attribute("data-rv-kind"){
                Some(kind @ ("header"|"bracket"))=>{
                    let Some((id,places))=extra.columns.get(&hash) else{continue};
                    if *id!=body{continue}
                    let bracket=kind=="bracket";
                    let slot=bracket.then(||self.bracket_slot(n,places,out).or_else(||self.stroke_slot(n,places,requests))).flatten();
                    // Even without a unique stroke, keep the true type
                    // of each separately identified declaration. Never
                    // attribute the first slot's lender to the others.
                    if bracket && slot.is_none() && !places.iter().all(|p|
                        matches!(self.column_label(n,hash,p,true),Some(Label::Column{
                            declaration:Some(_),source:None,..}))) {continue}
                    // A header describes the whole column. Lowering the
                    // same HIR pattern more than once does not add a name.
                    let mut seen=Vec::new();
                    for place in places{
                        if slot.is_some_and(|id|id!=place){continue}
                        if let Some(label)=self.column_label(n,hash,place,bracket){
                            if places.len()>1 {
                                if let Some(d)=self.declaration(place.local) {
                                    if seen.contains(&d.id){continue}
                                    seen.push(d.id);
                                }
                            }
                            out.push(caption(&w.base,i,label,START_BLOCK.start_location()));
                        }
                    }
                }
                Some("branch_line") if !placed.contains(&i)=>{
                    if let Some(label)=self.arm_caption(n,hash,extra){
                        out.push(caption(&w.base,i,label,START_BLOCK.start_location()))
                    }
                }
                Some("fn") if !placed.contains(&i)=>{
                    let Some(line)=n.attribute("data-rv-line").and_then(|x|x.parse::<usize>().ok()) else{continue};
                    for &at in calls.get(&line).into_iter().flatten(){
                        if let Some(label)=self.function_label(at,n,hash,line,extra){
                            out.push(caption(&w.base,i,label,at));
                            break
                        }
                    }
                }
                _=>{}
            }
        }
    }
}

#[derive(Default)]
struct StrokeIndex<'a> {
    centers:BTreeMap<&'a str,usize>,
    sides:BTreeMap<(&'a str,&'a str),Vec<usize>>,
    alternatives:Vec<usize>,
}

// Keep ordinary branch labels. Show the intact value across the bend
// only as the counterpart of a pattern taking one of two components.
// Compare actual decision edges, including every enclosing arm.
fn intact_alternative(strokes: &StrokeIndex<'_>, proofs: &[Proven], p: &Proven, id: &PlaceId) -> bool {
    let MarkWitness::DrawnSpan { arms, .. } = &p.domain.witness else { return false };
    let Some((here, outer)) = arms.split_last() else { return false };
    strokes.alternatives.iter().any(|&i| {
        let q = &proofs[i];
        if q.domain.body != p.domain.body ||
            !matches!(&q.fact, Fact::Access { place, .. } if &place.id == id) { return false }
        let MarkWitness::DrawnSpan { arms, .. } = &q.domain.witness else { return false };
        let Some((there, other)) = arms.split_last() else { return false };
        outer == other && here.len() == there.len() && here.iter().any(|t| t.2)
            && there.iter().any(|t| t.2)
            && here.iter().zip(there).all(|(&(a,b,yes), &(c,d,no))| a == c && b == d && yes != no)
    })
}

// Before painting, the rail itself is the pointer target. For a
// dotted stroke, layout leaves that target as a transparent path
// inside the same group, with both endpoints unchanged.
fn rail_end<'a>(n:Node<'a, '_>, start:bool) -> Option<(&'a str,&'a str)> {
    // On dashed rails, the group retains the exact original endpoints.
    // Check both the visible dashes and the continuous pointer path.
    if n.has_tag_name("g") && n.attribute("data-rv-state")==Some("full_privilege_uninit")
        && n.attribute("class")==Some("hollow tooltip-trigger") && !n.has_attribute("transform")
        && n.attribute("style")==Some("stroke-dasharray: 4 4;") {
        let mut parts=n.children().filter(|c|c.is_element());
        let (line,hit)=(parts.next()?,parts.next()?);
        let [x,y,u,v]=["x1","y1","x2","y2"].map(|k|n.attribute(k));
        let (x,y,u,v)=(x?,y?,u?,v?);
        if parts.next().is_some() || !line.has_tag_name("line") || !hit.has_tag_name("path")
            || line.attributes().len()!=5 || hit.attributes().len()!=2
            || line.attribute("style")?!="stroke-dasharray: 4 4;pointer-events:none"
            || hit.attribute("style")?!="fill:none;stroke:transparent;stroke-dasharray:none;pointer-events:stroke"
            || hit.attribute("d")?!=format!("M {x} {y} L {u} {v}")
            || ["x1","y1","x2","y2"].iter().any(|&k|line.attribute(k)!=n.attribute(k))
            || [x,y,u,v].iter().any(|s|!s.parse::<f64>().is_ok_and(f64::is_finite))
        {return None}
        return Some(if start {(x,y)} else {(u,v)})
    }
    if n.has_tag_name("line") {
        return if start {Some((n.attribute("x1")?,n.attribute("y1")?))}
            else {Some((n.attribute("x2")?,n.attribute("y2")?))};
    }
    if !n.has_tag_name("g") || n.attribute("data-rv-state")? != "revoked_privilege" ||
        n.has_attribute("transform") {return None}
    let hit = n.first_element_child()?;
    if !hit.has_tag_name("path") || hit.has_attribute("transform") ||
        hit.attribute("style")? != "fill:none;stroke:transparent;stroke-width:1.5px;pointer-events:stroke" {
        return None
    }
    let (a,b) = hit.attribute("d")?.strip_prefix('M')?.split_once('L')?;
    let (x,y) = if start {a} else {b}.split_once(' ')?;
    (x.parse::<f64>().ok()?.is_finite() && y.parse::<f64>().ok()?.is_finite()).then_some((x,y))
}

// A bevel has no separate leg attribute. Both of the lines it
// connects must be on the same arm, bound to the same stroke, and
// independently prove the same claim. Do not extend one
// segment's permission around a corner to a different interval.
fn restricted_bevel(
    nodes:&[Node<'_, '_>], strokes:&StrokeIndex<'_>, proofs:&[Proven],
    n:Node<'_, '_>, id:&str, side:&str, p:&Proven,
) -> Option<()> {
    let Fact::Access{place,access,..}=&p.fact else{return None};
    let center=nodes[p.node];
    let leg=center.attribute("data-rv-leg")?;
    if n.attribute("data-rv-leg").is_some_and(|s|s!=leg) ||
        !n.attribute("data-rv-mark")?.split(';').any(|k| k.strip_prefix("g=")==Some(leg)){return None}
    let matches=|s:Node<'_, '_>| s.attribute("data-rv-leg")==Some(leg) &&
        ["data-rv-kind","data-hash","data-rv-var","data-rv-line","data-rv-line-end",
         "data-rv-mark","data-rv-from-site","data-rv-to-site","data-rv-state"].iter()
         .all(|&k|s.attribute(k)==center.attribute(k));
    let start=rail_end(n,true)?;
    let stop=rail_end(n,false)?;
    let mut found=false;
    let mut next=None;
    for &index in strokes.sides.get(&(n.attribute("data-rv-mark")?,side))? {
        let line=nodes[index];
        if !matches(line){continue}
        let (owner,part)=line.attribute("data-rv-id")?.rsplit_once('/')?;
        if part!=side{return None}
        if owner==id && rail_end(line,false)?==start {found=true}
        if owner!=id && rail_end(line,true)?==stop &&
            next.replace(*strokes.centers.get(owner)?).is_some(){return None}
    }
    let other=&proofs[next?];
    let Fact::Access{place:q,access:other_access,..}=&other.fact else{return None};
    match (access,other_access) {
        (Access::PartMoved{..}|Access::Partial{..},Access::PartMoved{..}|Access::Partial{..})=>(),
        // At a join the checker can deny the whole place because one
        // arrival moved it. Another arrival can have moved just a
        // field. Require the same selected edge, endpoint, and exact
        // real-path field proof on both sides of this corner.
        (Access::Moved{possible:true},Access::Moved{possible:true})
            if p.fact==other.fact && p.domain.witness==other.domain.witness &&
                matches!(&p.domain.witness,MarkWitness::DrawnSpan{from:Cut::OnEdge(_,end),to,..}
                    if to.as_slice()==[Cut::Before(*end)]) &&
                p.execution.real_partial.as_ref().is_some_and(|field|
                    field.id!=place.id && place.id.contains(&field.id) &&
                    other.execution.real_partial.as_ref()==Some(field))=>(),
        // For a Box whose contents moved, or a value retained on
        // the other arm, require identical MIR observations as well
        // as identical endpoints, facts and rendered sentences.
        (Access::BoxContents{..},Access::BoxContents{..})
            if p.fact==other.fact && p.domain.witness==other.domain.witness=>(),
        // One interval can bend between two pieces of the same arm.
        // Require the entire active loan on both pieces, including the
        // same borrowed projection and all the same sampled locations.
        (Access::Constraint{through:true,entire:true,..},Access::Constraint{..})
            if p.execution.connector_loan==Some(LoanKind::Mutable) &&
                other.execution.connector_loan==p.execution.connector_loan &&
                p.fact==other.fact && p.domain.witness==other.domain.witness=>(),
        (Access::ReferenceSlot, Access::ReferenceSlot)
            if p.execution.connector_loan==Some(LoanKind::Mutable) &&
                other.execution.connector_loan==p.execution.connector_loan &&
                p.execution.field_borrows.is_some() &&
                p.execution.field_borrows==other.execution.field_borrows &&
                p.fact==other.fact && p.domain.witness==other.domain.witness=>(),
        (Access::Read,Access::Read)
            if p.fact==other.fact && p.domain.witness==other.domain.witness &&
                intact_alternative(strokes,proofs,p,&place.id)=>(),
        _=>return None,
    }
    (found && place.id==q.id && other.domain.body==p.domain.body && matches(nodes[other.node])
        && other.execution.phrase.is_none() && templates::render(other)==templates::render(p)).then_some(())
}

// Layout precedes companion captions. Check a one-interval turn on
// the original lines before changing them. The caption pass verifies
// it again on the surviving pointer paths.
pub(in super::super) fn loan_bend(
    nodes:&[Node<'_, '_>], proofs:&[Proven], n:Node<'_, '_>, p:&Proven,
) -> Option<()> {
    let (id,part)=n.attribute("data-rv-id")?.rsplit_once('/')?;
    let side=match part {"bevel1"=>"side1","bevel2"=>"side2",_=>return None};
    let mark=n.attribute("data-rv-mark")?;
    if nodes[p.node].attribute("data-rv-id")?!=id || p.execution.connector_loan!=Some(LoanKind::Mutable) {
        return None
    }
    let mut strokes=StrokeIndex::default();
    for (i,q) in proofs.iter().enumerate() {
        let Some(t)=nodes.get(q.node) else{continue};
        if t.attribute("data-rv-mark")!=Some(mark) || t.attribute("data-rv-kind")!=Some("branch_line") {continue}
        if t.attribute("data-rv-part").is_none() && q.execution.connector_loan==p.execution.connector_loan {
            let owner=t.attribute("data-rv-id")?;
            if strokes.centers.insert(owner,i).is_some(){return None}
        } else if t.attribute("data-rv-part")==Some(side) {
            strokes.sides.entry((mark,side)).or_default().push(q.node);
        }
    }
    restricted_bevel(nodes,&strokes,proofs,n,id,side,p)
}

// A second hit target never earns another event. Keep its source
// certificate by id, including the original path and occurrence, and
// independently bind the new surface to that occurrence.
pub(in super::super) fn related(nodes:&[Node<'_, '_>],columns:&marks::Columns,proofs:&mut Vec<Proven>,first:usize){
    // Hollow strokes have two painted sides and one central hit area.
    // Their owner, source interval and both endpoint sets must agree
    // before sharing a permission. A bevel can straddle two intervals.
    let mut strokes=StrokeIndex::default();
    for (i,p) in proofs.iter().enumerate().skip(first){
        if p.execution.one_moved {strokes.alternatives.push(i)}
        let n=nodes[p.node];
        if let Some(part @ ("side1"|"side2"))=n.attribute("data-rv-part"){
            if let Some(mark)=n.attribute("data-rv-mark"){
                strokes.sides.entry((mark,part)).or_default().push(p.node);
            }
        }
        if !matches!(p.fact,Fact::Access{..}|Fact::Caption{label:Label::Holding{..}}){continue}
        if n.attribute("data-rv-kind")==Some("branch_line") && n.attribute("data-rv-part").is_none(){
            if let Some(id)=n.attribute("data-rv-id"){strokes.centers.insert(id,i);}
        }
    }
    for j in first..proofs.len(){
        let (node,body)=(proofs[j].node,proofs[j].domain.body.clone());
        if !matches!(proofs[j].fact,Fact::Caption{label:Label::Arm{gray:false,..}}){continue}
        let n=nodes[node];
        let Some((id,part))=n.attribute("data-rv-id").and_then(|s|s.rsplit_once('/')) else{continue};
        let Some(&i)=strokes.centers.get(id) else{continue};
        let p=&proofs[i];
        let center=nodes[p.node];
        if p.domain.body!=body || p.execution.phrase.is_some() ||
            ["data-hash","data-rv-var","data-rv-line","data-rv-line-end",
                "data-rv-from-site","data-rv-to-site","data-rv-mark"].iter().any(|&k|n.attribute(k)!=center.attribute(k)){continue}
        match part {
            "line"|"side1"|"side2" if n.attribute("data-rv-leg")==center.attribute("data-rv-leg")=>(),
            "bevel1"|"bevel2" if n.attribute("data-rv-part")==Some(part) &&
                restricted_bevel(nodes,&strokes,proofs,n,id,if part=="bevel1"{"side1"}else{"side2"},p).is_some()=>(),
            _=>continue,
        }
        if let Fact::Caption{label:Label::Holding{place,ty,arm,start,stop}}=&p.fact{
            let label=Label::Holding{place:place.clone(),ty:ty.clone(),arm:arm.clone(),start:*start,stop:*stop};
            proofs[j]=caption(&p.domain,node,label,p.context[0].at());
            continue
        }
        let (explain,brief)=templates::render(p);
        let reason="same stroke, leg, interval and endpoint sets";
        let fact=Fact::Caption{label:Label::Related{original:i,reason,explain,brief,component:None}};
        proofs[j]=Proven{execution:Default::default(),node,domain:p.domain.clone(),context:p.context.clone(),
            route:p.route.clone(),fact,evidence:format!("{reason}, proof {i}"),arm:None,cue:None,order:p.order,
            both:None,expansion:None,capture:None,departure:None,last_read:None,approach:None,contrast:None};
    }
    let shadow_columns=shadow::Columns::read(nodes,proofs,first);
    let mut headers=BTreeMap::new();
    for p in proofs.iter().skip(first){
        if let Fact::Caption{label:Label::Column{place,hash,bracket:false,..}}=p.fact(){
            headers.insert((p.domain.body.def_index(),*hash),place.clone());
        }
    }
    let mut by_line=BTreeMap::<&str,Vec<usize>>::new();
    let mut field_exits = BTreeMap::<usize, Vec<usize>>::new();
    let mut placed=BTreeSet::new();
    let mut taken=Vec::new();
    for (i,p) in proofs.iter().enumerate().skip(first){
        placed.insert(p.node);
        if matches!(p.fact(),Fact::Caption{..}) || (!book_scope::component_parent(p) && !scope_exit::component_parent(p) &&
            !matches!(p.execution.phrase,None|Some(templates::Phrase::Input(_)|templates::Phrase::Coerced{..})) &&
            !matches!(p.fact,Fact::Activate{..}|Fact::End{..})) || p.capture().is_some(){continue}
        if matches!(p.fact,Fact::PartTaken{..}){taken.push(i)}
        if let (Some((_, _, lexical)), Some(_)) = (p.execution.jump_dot, p.execution.scope_end)
        {
            field_exits.entry(lexical).or_default().push(i);
        }
        if let Some(line)=nodes[p.node].attribute("data-rv-line"){by_line.entry(line).or_default().push(i)}
    }
    // Do not make a second hit target at a shared pixel. Distinct
    // functions can start and finish on the very same source row.
    let center=|n:Node<'_, '_>|n.descendants().find_map(|x|Some((x.attribute("cx")?.to_owned(),x.attribute("cy")?.to_owned())));
    let mut occupied=placed.iter().filter_map(|&i|center(nodes[i])).collect::<BTreeSet<_>>();
    for (node,&n) in nodes.iter().enumerate(){
        if placed.contains(&node) || !n.has_attribute("data-tooltip-text"){continue}
        let Some(kind @ ("arrow"|"call"|"dot"))=n.attribute("data-rv-kind") else{continue};
        let coord=if kind=="dot"{center(n)}else{None};
        if coord.as_ref().is_some_and(|k|occupied.contains(k)){continue}
        let Some(event)=n.attribute("data-rv-event") else{continue};
        let Some(line)=n.attribute("data-rv-line") else{continue};
        let ids=by_line.get(line).map_or(&[][..],Vec::as_slice);
        let member=|s:&str|event.split('+').any(|e|e==s);
        let mut messages=BTreeSet::new();
        let join=kind=="dot" && member("branch_join");
        let exits = line.parse().ok().and_then(|l: usize| field_exits.get(&l))
            .into_iter().flatten().filter(|_| kind == "dot" && member("owner_go_out_of_scope"));
        let local = ids.iter().chain(taken.iter().filter(|_|join));
        for (&i, off_row) in local.map(|i| (i, false)).chain(exits.map(|i| (i, true))) {
            let p=&proofs[i];
            let body=p.domain.body.def_index();
            let Some(handle)=n.attribute("data-rv-mark") else{continue};
            if !handle.split(';').any(|s|s.strip_prefix("b=").and_then(|x|x.parse::<u32>().ok())==Some(body)){continue}
            let arg=|key:&str|shadow_columns.argument(n,p,key,handle);
            let column=n.attribute("data-hash").and_then(|s|s.parse().ok()).and_then(|h|columns.get(&h))
                .filter(|(b,_)|*b==body).map(|(_,ps)|ps);
            let on=|id:&PlaceId|column.is_some_and(|ps|ps.contains(id));
            let same=|q:&PlaceId|column.is_some_and(|ps|ps.iter().any(|x|q.contains(x)));
            let effect=|key:&str|n.attribute("data-rv-effect").is_some_and(|s|s.split_whitespace().any(|t|t==key));
            let location=|at:Location|arg("at=").is_some_and(|s|s.split("%2C").any(|x|
                x==format!("{}.{}",at.block.as_u32(),at.statement_index)));
            let mut field_end=None;
            let reason=match (&p.fact,&p.domain.witness) {
                (Fact::End{loan,..},MarkWitness::Edge(at,to)) if kind=="dot" && member("lent_with_parent") &&
                    same(&loan.source.id) && loan.index.is_some_and(|idx|effect(&format!("BorrowEnd@{at:?}~{to:?}/loan{idx}")))=>
                        "end edge on a field borrowed with its owner",
                (Fact::Store{dest,..},MarkWitness::Point(cut)) if kind=="dot" && member("acquire") &&
                    same(&dest.id) && location(cut.at()) && n.attribute("data-rv-effect").is_some_and(|effects|
                        nodes[p.node].attribute("data-rv-effect").is_some_and(|source|effects.split_whitespace()
                            .any(|e|e.starts_with("Init@") && source.split_whitespace().any(|x|e==x))))=>"same initialization of whole product",
                (Fact::Activate{loan,site,method},_) if kind=="call" && event=="pass_by_mutable_reference"=>{
                    let Some(idx)=loan.index else{continue};
                    let name=match (site,method){
                        (ActivationSite::Call|ActivationSite::Direct,Some(m))=>&m.method,
                        (ActivationSite::SliceInput(p),_)=>&p.callee,
                        _=>continue,
                    };
                    if !effect(&format!("Borrow@{}/loan{idx}",loan.issue)) || arg("t=")!=Some(name.as_str()) ||
                        !column.is_some_and(|ps|ps.iter().any(|q|q.contains(&loan.source.id))) {continue}
                    "activated receiver at this call"
                }
                (Fact::Signature{input:Some(src),dest,receiver:true,..},_) if
                    kind=="arrow" && event=="static_borrow" && dest.ty==Category::SharedRef &&
                    arg("f=").and_then(|s|s.split('@').next())==Some(src.name.strip_prefix('*').unwrap_or(&src.name)) &&
                    arg("t=").and_then(|s|s.split('@').next())==Some(&dest.name)=>"signature connects this receiver and result",
                (Fact::HeldThrough{loan,second,holder,..},_) if kind=="arrow" && event=="static_borrow"
                    && arg("t=")==Some(holder.name.as_str()) && std::iter::once(loan).chain(second.iter()).any(|l|
                        l.kind==LoanKind::Shared && arg("f=")==Some(l.source.name.as_str()) &&
                        l.index.is_some_and(|i|n.attribute("data-rv-loan").and_then(|x|x.parse().ok())==Some(i)))=>"loan through result",
                (Fact::End{loan,..},witness) if kind=="arrow" &&
                    matches!(event,"static_die"|"mutable_die")=>{
                    let Some(idx)=loan.index else{continue};
                    let edge=|w:&MarkWitness|matches!(w,MarkWitness::Edge(at,to)
                        if effect(&format!("BorrowEnd@{at:?}~{to:?}/loan{idx}")));
                    let end=edge(witness) || matches!(witness,MarkWitness::Union(ws) if ws.iter().any(edge));
                    // An indirect return (e.g. longest) does not identify
                    // a unique borrower. Name only the proven lender here.
                    if (event=="mutable_die")!=(loan.kind==LoanKind::Mutable) || !end ||
                        arg("t=").and_then(|x|x.split('@').next())!=Some(loan.source.name.as_str()) ||
                        loan.receiver.as_ref().is_some_and(|x|arg("f=").and_then(|s|s.split('@').next())!=Some(x.name.as_str())){continue}
                    "same lender, loan and end edge"
                }
                (Fact::Borrow{loan,..}|Fact::Reserve{loan,..},_)=>{
                    let Some(idx)=loan.index else{continue};
                    if !effect(&format!("Borrow@{}/loan{idx}",loan.issue)) &&
                        !(kind=="arrow" && arg("b=")==Some(&body.to_string()) &&
                          n.attribute("data-rv-loan").and_then(|x|x.parse().ok())==Some(idx) &&
                          matches!(p.fact,Fact::Borrow{to:Some(Destination::Call{..}),..})){continue}
                    let mutable=loan.kind==LoanKind::Mutable;
                    match kind{
                        "arrow" if event==if mutable{"mutable_borrow"}else{"static_borrow"} &&
                            arg("f=").and_then(|x|x.split('@').next())==Some(loan.source.name.as_str()) &&
                            loan.receiver.as_ref().is_none_or(|h|arg("t=").and_then(|x|x.split('@').next())==Some(h.name.as_str()))=>"same loan and lender",
                        "call" if column.is_some_and(|ps|ps.iter().any(|q|q.contains(&loan.source.id))) && event==if mutable{"pass_by_mutable_reference"}else{"pass_by_static_reference"} &&
                            arg("t=").is_some_and(|name|!name.is_empty() && match p.fact(){
                                Fact::Borrow{usage:Some(BorrowUse::Assertion{mac,..}),..}=>name==format!("{mac}!"),
                                Fact::Borrow{usage:Some(BorrowUse::Environment{passed:Some(pass),..}),..}=>name==format!("closure%20{}",pass.callee),
                                Fact::Borrow{..} if matches!(&p.execution.phrase,Some(templates::Phrase::Input(a)) if a.callee==name)=>true,
                                Fact::Borrow{formatting:Some(m),..}=>name==format!("{}!",m.mac),
                                Fact::Borrow{usage:Some(BorrowUse::MacroTuple{mac,..}),..}=>name==format!("{mac}!"),
                                Fact::Borrow{to:Some(Destination::Call{callee,..}),..}=>name==callee,
                                _=>false,
                            })=>"same call operand and loan",
                        "dot" if on(&loan.source.id) && member(if mutable{"mutable_lend"}else{"static_lend"})=>"same lender and issue",
                        "dot" if member("lent_with_parent") && same(&loan.source.id)=>"field borrowed with owner",
                        _=>continue,
                    }
                }
                (Fact::PartTaken{place,..},MarkWitness::Point(cut)) if join && on(&place.id)=>{
                    // The same move is recorded on the join. Independently
                    // require the denial to persist on its outgoing stroke.
                    let key=format!("Move@{:?}/",cut.at());
                    if !n.attribute("data-rv-effect").is_some_and(|s|s.split_whitespace().any(|x|x.starts_with(&key))) ||
                        !ids.iter().any(|&j|{
                            let q=&proofs[j];
                            let after=nodes[q.node];
                            q.domain.body==p.domain.body && after.attribute("data-rv-kind")==Some("line") &&
                                after.attribute("data-rv-from-site").is_some_and(|site|n.attribute("data-rv-site")
                                    .is_some_and(|s|s.split_whitespace().any(|t|t==site))) &&
                                matches!(&q.fact,Fact::Access{access:Access::PartMoved{..}|Access::Partial{..},place:x,..} if x==place)
                        }){continue}
                    "move into a join with a still partially moved owner"
                }
                (Fact::Copy{source,..},MarkWitness::Point(cut)) if kind=="arrow" && event=="copy" &&
                    arg("f=")==Some(source.name.as_str()) && arg("t=")==Some("index") &&
                    source.id.projection.is_empty() && effect(&format!("Copy@{:?}/{:?}",cut.at(),source.id.local))=>
                        "index reads this exact operand",
                (Fact::Parameter{part:None,dest,..},_) if kind=="dot" && member("init_ref_param") && on(&dest.id)=>"parameter entry",
                (Fact::Drop{place,..}|Fact::StorageEnd{place,..}|Fact::CheckedUse{place,..},MarkWitness::Point(cut))
                    if kind=="dot" && same(&place.id) && (member("owner_go_out_of_scope") && location(cut.at()) ||
                        // (On an early way out, the drop its owner has there.)
                        member("exit_path_scope_end") && !on(&place.id) && effect(&format!("Drop@{:?}/{:?}",cut.at(),place.id.local)))=>{
                    if !on(&place.id){
                        // Never replay the parent's list of dropped and
                        // moved siblings under an unrelated field. Bind
                        // the component to its checked column header and
                        // the actual end of the containing local.
                        let Some(hash)=n.attribute("data-hash").and_then(|s|s.parse().ok()) else{continue};
                        let Some(child)=headers.get(&(body,hash)) else{continue};
                        if !place.id.contains(&child.id) || !child.id.projection.iter()
                            .all(|x|matches!(x,crate::facts::EndProjection::Field(_))){continue}
                        let Some(end)=p.execution.scope_end else{continue};
                        field_end=Some((child,place,end));
                    }
                    "same scope end on a component"
                }
                (Fact::Copy{source,..}|Fact::Move{source,..},MarkWitness::Point(cut)) if kind=="dot" &&
                    on(&source.id) && location(cut.at()) && (matches!(p.fact,Fact::Copy{..}) && member("duplicate") ||
                    matches!(p.fact,Fact::Move{..}) && member("move"))=>"same source and instruction",
                _=>continue,
            };
            // The parent sentence is one part of a joined explanation.
            // Only a separately proved child caption can stand alone.
            if (off_row || book_scope::component_parent(p) || scope_exit::component_parent(p)) && field_end.is_none() {
                continue;
            }
            let terminal = field_end.and_then(|(child, _, _)| {
                let (jump, _, _) = p.execution.jump_dot?;
                let &(ref id, i) = p.execution.jump_fields.iter()
                    .find(|(place, _)| place == &child.id)?;
                let dest = nodes.get(i)?;
                let hash = dest.attribute("data-hash")?.parse().ok()?;
                let here = headers.get(&(body, hash))?;
                (off_row && id == &here.id && here == child && !placed.contains(&i)
                    && dest.attribute("data-rv-kind") == Some("dot")
                    && dest.attribute("data-rv-line")?.parse::<usize>().ok()? == jump
                    && center(*dest).is_some_and(|xy| !occupied.contains(&xy))).then_some(i)
            });
            let (explain,brief)=if let Some((child,place,_))=field_end{
                let path = if off_row && terminal.is_none() {
                    let Some((row, kind, _)) = p.execution.jump_dot else { continue };
                    templates::at_jump(templates::prefix(p), row, kind)
                } else {
                    templates::prefix(p).unwrap_or_default()
                };
                let name=&child.name;
                let parent=&place.name;
                (format!("{path}{name} goes out of scope with {parent}."),
                 format!("{path}{name} leaves scope with {parent}."))
            }else if kind=="dot" && matches!(p.execution.phrase,Some(templates::Phrase::Coerced{..})){
                // This dot and the adjacent call glyph share one
                // hover. Use the complete, already verified pair
                // including its argument name, not a second, shorter
                // statement of just the borrow.
                let Some(q)=proofs.get(i+1).filter(|q|q.node==p.node &&
                    q.domain.body==p.domain.body && matches!(q.execution.phrase,Some(templates::Phrase::AsParameter)))
                    else{continue};
                let (a,b)=templates::render(p);
                let (c,d)=templates::render(q);
                (format!("{a} {c}"),format!("{b} {d}"))
            }else{templates::hover(p)};
            if [&explain,&brief].iter().any(|s|s.split_whitespace().count()>25){continue}
            if !messages.insert((explain.clone(),brief.clone())){continue}
            let node = terminal.unwrap_or(node);
            if let Some(k) = terminal.map_or_else(|| coord.clone(), |i| center(nodes[i])) {
                occupied.insert(k);
            }
            let fact=Fact::Caption{label:Label::Related{original:i,reason,explain,brief,
                component:field_end.map(|(child,_,end)|(child.clone(),format!("{end:?}")))}};
            proofs.push(Proven{execution:Default::default(),node,domain:p.domain.clone(),
                context:p.context.clone(),route:p.route.clone(),fact,evidence:field_end.map_or_else(||
                    format!("{reason}, proof {i}"),|(child,_,end)|format!("{reason}, proof {i}, {:?} ends at {end:?}",child.id)),
                arm:None,cue:None,order:p.order,both:None,expansion:None,capture:None,
                departure:None,last_read:None,approach:None,contrast:None});
        }
    }
    shadow_columns.describe(nodes,proofs,first);
}

// Each occurrence still covers its own bytes. Copy the grouped
// wording to a related join only if *both* moves were independently
// attached there. Never leave a dangling clause on either target.
fn result_branch<'a>(p: &'a Proven, q: &Proven, truth: bool) -> Option<(&'a Named, &'a Named, &'a Named, &'a str)> {
    let Fact::Handoff { delivery: d } = &p.fact else { return None };
    let ItemOrigin::Binding { place, mode: Pass::Move } = &d.origin else { return None };
    let Recipient::Binding { root, dest } = &d.destination else { return None };
    let [Component::Variant { variant_name, index: 0, arity: 1, .. }] = &d.components[..] else { return None };
    let Fact::Consumed { source, recipient: None, mutable: false, replaced: false, macro_name: None, .. } = &q.fact
        else { return None };
    let owner = p.execution.result_owner.as_ref()?;
    let Cue::Boolean { tested, value } = p.cue()? else { return None };
    let head = templates::prefix(p)?;
    if !d.source_side || d.receipt || d.mode != Pass::Move || d.parcel.is_some() || d.extracted ||
        d.input.as_ref() != Some(&place.id) || !place.components.is_empty() ||
        root != &owner.id || dest.components != d.components || dest.id.local != root.local ||
        p.domain.witness != MarkWitness::Point(Cut::At(d.read)) || source != place ||
        q.domain.witness != p.domain.witness || q.arm != p.arm || p.cue != q.cue ||
        *value != truth || templates::prefix(q).as_ref() != Some(&head) ||
        head != format!("When {} is {truth}, ", tested.name) && (truth || head != "In the else branch, ") ||
        ![owner, place, tested].iter().all(|n| n.name.split_whitespace().count() == 1) ||
        q.execution.assignment_order.is_some() { return None }
    Some((place, owner, tested, variant_name))
}

fn opposite_moves(p: &Proven, q: &Proven, a: &Proven, b: &Proven) -> bool {
    let (Some((test, yes)), Some((other, no))) = (p.arm, q.arm) else { return false };
    if test != other || yes == no || [p, q, a, b].iter().any(|r|
        r.domain.body != p.domain.body || r.execution.phrase.is_some() ||
        r.capture.is_some() || r.execution.poll.is_some() || r.contrast.is_some() ||
        r.both.is_some() || r.execution.completion.is_some()) { return false }
    let (Some((x, d, t, v)), Some((y, e, u, w))) =
        (result_branch(p, a, true), result_branch(q, b, false)) else { return false };
    x == y && d == e && t == u && matches!((v, w), ("Ok", "Err") | ("Err", "Ok"))
}

pub(in super::super) fn group_pairs(proofs: &mut [Proven], first: usize) {
    let mut nodes = BTreeMap::<_, Vec<usize>>::new();
    let mut echoes = BTreeMap::<_, Vec<usize>>::new();
    for (i, p) in proofs.iter().enumerate().skip(first) {
        nodes.entry(p.node).or_default().push(i);
        if let Fact::Caption { label: Label::Related { original, .. } } = p.fact() {
            echoes.entry(*original).or_default().push(i);
        }
    }
    for members in nodes.values() {
        // The two variants of one Result consume the very same
        // binding on complementary edges. Keep the four certificates.
        if let &[i, j, k, l] = members.as_slice() {
            if members.iter().all(|m| !echoes.contains_key(m)) &&
                opposite_moves(&proofs[i], &proofs[j], &proofs[k], &proofs[l]) {
                use templates::Phrase::*;
                for (&m, part) in members.iter().zip([TrueMove, FalseMove, Unavailable, EitherMove]) {
                    proofs[m].execution.phrase = Some(part);
                }
            }
        }
        let &[i, j] = members.as_slice() else { continue };
        let (x, y) = (&proofs[i], &proofs[j]);
        let (Fact::PartTaken { place, some_pair: Some(a), .. },
             Fact::PartTaken { place: other, some_pair: Some(b), .. }) = (x.fact(), y.fact())
            else { continue };
        let (MarkWitness::Point(Cut::At(s)), MarkWitness::Point(Cut::At(t))) =
            (&x.domain.witness, &y.domain.witness) else { continue };
        if place != other || x.domain.body != y.domain.body || a != b ||
            [s.block.as_u32(), s.statement_index as u32, t.statement_index as u32] != a[2..] ||
            s.block != t.block || x.route != y.route || x.cue != y.cue || x.arm != y.arm ||
            x.arm.is_none() || x.cue.is_none() || x.execution.phrase.is_some() || y.execution.phrase.is_some() ||
            templates::prefix(x).as_deref() != Some("In the Some arm, ") ||
            templates::prefix(x) != templates::prefix(y) { continue }
        let lhs = echoes.get(&i).map_or(&[][..], Vec::as_slice);
        let rhs = echoes.get(&j).map_or(&[][..], Vec::as_slice);
        if lhs.len() != rhs.len() || !lhs.iter().zip(rhs).all(|(&l, &r)|
            nodes[&proofs[l].node] == [l, r]) { continue }
        proofs[i].execution.phrase = Some(templates::Phrase::BothSome);
        proofs[j].execution.phrase = Some(templates::Phrase::NoWhole);
        for (id, copies) in [(i, lhs), (j, rhs)] {
            let (long, short) = templates::sentence(&proofs[id], id == j);
            for &k in copies {
                if let Fact::Caption { label: Label::Related { explain, brief, .. } } = &mut proofs[k].fact {
                    *explain = long.clone();
                    *brief = short.clone();
                }
            }
        }
    }
}
