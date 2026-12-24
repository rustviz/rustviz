//! Inspect the marks before the SVG renderer assigns any coordinates.
use super::*;
use super::graph_lines::{lines,svg,strokes::stretches};
use crate::{checker::{self,inventory::owners}};
use crate::checker::session;
use rustc_middle::ty::TyCtxt;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) fn inspect(tcx:TyCtxt<'_>,full:bool) -> Value {
    use checker::inventory::anchors;
    let names=anchors::Names::scan(tcx);
    let mut audit=super::structure::Audit::default();
    let mut counts = BTreeMap::<String,usize>::new();
    let mut unknown=vec![];
    let mut skipped=vec![];
    let mut bodies=vec![];
    let mut missing=BTreeMap::<String,usize>::new();
    for def in owners(tcx) {
        let omitted=session::begin(tcx,def);
        if let Some(reason)=omitted {
            skipped.push(format!("{} {reason:?}",tcx.def_path_str(def)));
            continue;
        }
        let t=checker::read(tcx,def);
        let mut p=project(&t);
        for a in &t.steps {
            if let Some(cause) = a.unlisted { *missing.entry(format!("{cause:?}")).or_default()+=1; }
        }
        if full {
            let file = tcx.sess.source_map().lookup_source_file(t.source.span.lo());
            if let Some(src) = &file.src {
                let data:Vec<_> = src.lines().collect();
                for (row,_,s) in &mut p.graph.source {
                    if let Some(text)=data.get(row.saturating_sub(1)) { *s=text.to_string(); }
                }
            }
        }
        let picture=match p.draw(&t) {
            Ok(picture)=>picture,
            Err(cause)=>{
                unknown.push((t.name.clone(),format!("{cause:?}")));
                *counts.entry("structure.2.missing-end".into()).or_default()+=1;
                audit.examples.entry("2.missing-end").or_insert_with(||format!("{} {cause:?}",t.name));
                continue;
            }
        };
        audit.body(&t,&p,&picture);
        for (r,&n) in &picture.hidden.by { *counts.entry(format!("hidden.{r:?}")).or_default()+=n; }
        let mut marks=vec![];
        let mut positions=vec![];
        let mut record = |label:String,kind:&str,first:usize,last:usize,mark:&Mark| {
            let text=mark.text();
            let inside=matches!(&mark.causes[..],[r] if matches!(r.data,rustviz_words::Fact::State(
                rustviz_words::Stretch::Inside{above,below}) if above==first && below==last && kind=="line"));
            if text.is_empty()!=inside { unknown.push((t.name.clone(),format!("{label} {kind} L{first}-{last}"))); }
            for w in text.wordings() {
                *counts.entry(format!("kind.{}",w.number())).or_default()+=1;
                *counts.entry(format!("word.{}",w.id())).or_default()+=1;
            }
            *counts.entry(format!("mark.{kind}")).or_default()+=1;
            let words=text.words();
            if full { marks.push(json!([first,last,label,kind,words,{"proof":mark,"sentences":text}])); }
        };
        for col in &picture.columns {
            let d=&col.drawn;
            if !col.header.text().is_empty() {
                record(d.name.clone(),"header",t.vars[col.slot].row,t.vars[col.slot].row,&col.header);
            }
            for (dot,m) in d.dots.iter().zip(&col.dots) {
                record(d.name.clone(),"dot",dot.row,dot.row,m);
            }
            for (piece,ms) in d.pieces.iter().zip(&col.lines) {
                for ((first,last),m) in stretches(d,piece).into_iter().zip(ms) {
                    record(d.name.clone(),"line",first,last,&m.mark());
                    if full {
                        let r=&m.site;
                        let slot=col.slot;
                        let st=t.state(slot,m.point());
                        positions.push(json!([first,last,slot,t.vars[slot].label,t.vars[slot].row,r.at,r.way,
                            [st.readable,st.writable,st.movable,st.assignable],serde_json::to_value(m.mark().text()).unwrap()[0],piece.edges]));
                    }
                }
            }
        }
        for a in &picture.arrows {
            let n=a.at;
            let label=|tip| match tip {
                End::Dot(c,_)=>picture.columns[c].drawn.name.clone(),
                End::Call(q)=>explain::call_name(&t,q).label().to_owned(),
                End::Caller=>"caller".to_string(),
                End::Expression{..}=>"return".to_string(),
            };
            record(format!("{} → {}",label(a.from),label(a.to)),"arrow",t.source.sites[n].row,t.source.sites[n].row,&a.mark);
        }
        if full {
            let drawn:Vec<_> = picture.columns.into_iter().map(|c| c.drawn).collect();
            let keys=(0..t.steps.len()).map(|n|anchors::place(tcx,&t,n)).collect::<Vec<_>>();
            bodies.push(json!({"name":t.name,"gaps":t.source.gaps,"insertions":t.source.insertions,"bindings":names.columns(tcx,&t),"instructions":keys,
                "arms":t.source.sites.iter().map(|s|&s.arms).collect::<Vec<_>>(),"ledger":p.ledger,"arrows":picture.arrows,
                "positions":positions,"graph":p.graph.to_text(),"lines":lines::to_text(&drawn),"marks":marks,
                "svg":svg::render(&p.graph,&drawn),"hidden":picture.hidden}));
        }
    }
    crate::checker::budget::finish();
    counts.extend(audit.totals);
    json!({"counts":counts,"violations":audit.examples,"unknown":unknown,"skipped":skipped,"missing":missing,"bodies":bodies})
}

/// Audit the gap table independently of the reasons selected for an
/// end. Include gaps inside a line where there is no room for a stroke.
impl Plan {
    /// Original event data, their occurrences and the row subgraphs.
    /// No verdicts from the intersection pass are exported here.
    pub fn inspected_paths(&self,p:&Picture)->Value {
        let proof=|slot:Option<usize>,roles:Vec<&str>,pins:&[ledger::Reason],paths:&BTreeMap<usize,Vec<lines::Visit>>| {
            let steps=paths.iter().map(|(row,v)| {
                let nodes=v.iter().map(|s|(s.point,s.jump,&s.inputs,&s.exits,&s.pins)).collect::<Vec<_>>();
                (row,nodes)
            }).collect::<Vec<_>>();
            json!([slot,pins,steps,roles])
        };
        let mut out=p.columns.iter().enumerate().map(|(c,d)|
            proof(Some(d.slot),self.graph.columns[c].marks.iter().map(|m|m.what.as_str()).collect(),&self.pins[c],&d.drawn.visits)).collect::<Vec<_>>();
        if !p.caller.is_empty() {out.push(proof(None,vec![],&self.returns(),&p.caller));}
        Value::Array(out)
    }
    pub fn inspected_gaps(&self,t:&checker::Table) -> Value {
        use rustviz_words::{Fact,State,Stretch};
        let slots=t.relations.ends.iter().map(|r| {
            let s=t.borrows[r.loan].place;
            (self.column[s].map(|c|self.slots[c]),&t.vars[s].name.place)
        }).collect::<Vec<_>>();
        let gaps=self.gaps.borrow();
        let table=gaps.iter().map(|(&(c,at,row),answer)| {
            let state=&answer.status;
            let limit=if let State::Lent(_)=state {
                let fact=Fact::<()>::State(Stretch::Here(state.clone()));
                let say=rustviz_words::caption([&fact]);
                Some((say.words(),say))
            } else {None};
            (self.slots[c],at,limit,&answer.loans,row)
        }).collect::<Vec<_>>();
        let omitted=self.hidden.entries.iter().map(|(reason,e)|(e.fact,reason)).collect::<Vec<_>>();
        json!({"slots":slots,"states":table,"omitted":omitted})
    }
}
