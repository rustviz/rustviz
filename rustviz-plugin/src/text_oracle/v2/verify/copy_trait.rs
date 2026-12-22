//! A copy operand says what happened. Only a separate trait query
//! answers why that type can be copied. Explain the distinction once
//! for a named place, at an actual transfer if one is drawn.
use super::*;
use rustc_middle::ty::TypeVisitableExt;

#[derive(Debug)]
pub(super) struct Classification {
    rank:u8, key:String, subject:Named, ty:String, copy:bool, origin:&'static str, evidence:String,
    pub(super) readable: Option<Location>,
}

impl Compiler<'_, '_>{
    pub(super) fn classification(&self,p:&Proven)->Option<Classification>{
        let (subject,rank,origin)=match &p.fact{
            Fact::Consumed{source,..}=>(source,0,"Consumed"),
            Fact::Copy{source,to,..} if !matches!(to,Destination::Unspecified)=>(source,0,"Copy"),
            Fact::Move{source,to,..} if !matches!(to,Destination::Unspecified)=>(source,1,"Move"),
            _=>return None
        };
        if !subject.components.is_empty() || subject.ty!=Category::Value ||
            !self.names.contains_key(&subject.id.local) || self.shadowed.contains(&subject.id.local) ||
            !self.mir.local_decls[subject.id.local].is_user_variable(){return None}
        let q=state::State::product_place(self,&subject.id)?;
        if self.named(q)?.id!=subject.id{return None}
        let t=q.ty(self.mir,self.tcx).ty;
        let ty=match t.kind(){
            ty::Adt(def,_) if !def.is_union()=>self.tcx.item_name(def.did()).to_string(),
            ty::Tuple(fields) if !fields.is_empty()=>"tuple".into(),
            ty::Array(..)=>"array".into(),
            ty::Bool|ty::Char|ty::Int(_)|ty::Uint(_)|ty::Float(_)=>t.to_string(),
            _=>return None,
        };
        if t.has_aliases() || t.has_param() || ty.split_whitespace().count()!=1{return None}
        let copy=self.tcx.type_is_copy_modulo_regions(self.mir.typing_env(self.tcx),
            self.tcx.erase_and_anonymize_regions(t));
        if (origin=="Copy")!=copy{return None}
        let owner = self.tcx.def_path_str(self.mir.source.def_id());
        let evidence=format!("{q:?}: {t:?}, type_is_copy_modulo_regions = {copy} in {owner}");
        Some(Classification{rank,key:format!("{t:?}"),subject:subject.clone(),ty,copy,origin,evidence,readable:None})
    }
}

pub(in super::super) fn explain(printed:&mut Vec<Proven>,first:usize){
    let mut best=BTreeMap::new();
    for (i,p) in printed.iter().enumerate().skip(first){
        let Some(c)=&p.execution.copy_trait else{continue};
        if p.capture.is_some() || p.execution.poll.is_some() ||
            p.execution.phrase.is_some() || p.execution.completion.is_some() ||
            p.approach.is_some() || p.departure.is_some() || p.contrast.is_some() ||
            p.both.is_some() || p.arm.is_some() && p.cue.is_none(){continue}
        // This reason is given once per type. Prefer a fully
        // qualified site over a local outcome after a join.
        let local = matches!(p.cue, Some(Cue::Question { prior: None, .. }));
        let order=(local,c.rank,usize::from(p.arm.is_some()),i);
        best.entry((p.domain.body.def_index(),c.key.clone())).and_modify(|old|*old=order.min(*old)).or_insert(order);
    }
    let mut added=Vec::new();
    let mut paired=Vec::new();
    for (_,_,_,i) in best.into_values(){
        // A projected destination uses two extra Brief words. Pair
        // it with the shorter type reason on this very dot.
        let field=templates::transfer(&printed[i],&printed[first..]).and_then(|q|{
            let Fact::Move{to:Destination::Place(dest),..}=q.fact() else{return None};
            (!dest.components.is_empty() && dest.name.split_whitespace().count()==1 &&
                dest.components.iter().all(|x|matches!(x,Component::Tuple(_)|Component::Field{..})))
                .then(||dest.clone())
        });
        let p=&mut printed[i];
        let Some(Classification{subject,ty,copy,origin,mut evidence,readable,..})=p.execution.copy_trait.take() else{continue};
        if let Some(at) = readable {
            evidence.push_str(&format!(" | named source still readable at {at:?} after the copy"));
        }
        let fact=Fact::CopyBehavior{subject,ty,copy,origin:origin.into()};
        let mut q=Proven{execution:Execution{continuation:p.execution.continuation,readable_after_copy:readable,..Default::default()},
            last_read:None,contrast:None,both:None,approach:None,node:p.node,route:vec![],
            domain:p.domain.clone(),fact,order:p.order,evidence,arm:p.arm,context:p.context.clone(),
            departure:None,cue:p.cue.clone(),expansion:None,capture:None};
        if !copy && p.execution.assignment_order.is_none() && field.is_some(){
            p.execution.consumed_place=field;
            let (a,b)=templates::render(p);
            if a.split_whitespace().count()<=25 && b.split_whitespace().count()<=25{
                q.execution.short_reason=true;
            }else{p.execution.consumed_place=None}
        }
        // Attach the type explanation to a direct, single move.
        // Preserve both certificates and separate byte ranges.
        if !copy && p.arm.is_none() && p.execution.assignment_order.is_none() &&
            templates::prefix(p).is_none() &&
            matches!(&p.fact,Fact::Consumed{recipient:Some(_),replaced:false,macro_name:None,..}) {
            q.execution.phrase=Some(templates::Phrase::NonCopyReason);
            p.execution.phrase=Some(templates::Phrase::NonCopyMove);
            let (a,b)=templates::render(&q);
            let (x,y)=templates::render(p);
            if a.split_whitespace().chain(x.split_whitespace()).count()<=25 &&
                b.split_whitespace().chain(y.split_whitespace()).count()<=25{
                paired.push((i,q));
                continue
            }
            p.execution.phrase=None;
            q.execution.phrase=None;
        }
        let (a,b)=templates::render(&q);
        if a.split_whitespace().count()<=25 && b.split_whitespace().count()<=25{added.push(q)}
    }
    paired.sort_by_key(|(index,_)|*index);
    for (i,p) in paired.into_iter().rev(){printed.insert(i,p)}
    printed.extend(added);
}
