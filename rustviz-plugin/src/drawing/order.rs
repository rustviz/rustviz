//! Order on a single dot. The position of a piece in the source
//! breaks ties between independent arms and simultaneous actions.
use super::{graph_lines::rows, ledger::*, plan::Mark, visits::Work, ways::Occurrences};
use crate::checker::*;
use rustviz_words::{Destruction,Event,Fact};
use std::collections::BTreeMap;

fn exit(r:&Reason)->bool {
    matches!(&r.data,Fact::Event {
        what:Event::Leaves {..} | Event::Destruction(Destruction::Part {..}),..
    })
}

fn together(t:&Table,a:&Reason,b:&Reason)->bool {
    // A cleanup and its StorageDead attest to one exit. A single
    // release can similarly be reached on several different edges.
    match (a.fact,b.fact) {
        (Key::End(i),Key::End(j))=>t.relations.ends[i].loan==t.relations.ends[j].loan,
        // Two jumps can witness one conditional exit by different
        // forks. Both must follow the actions on either approach.
        _ if exit(a) && exit(b)=>a.jump==b.jump || matches!((&a.data,&b.data),
            (Fact::Event {what:x,when:l,may:p},Fact::Event {what:y,when:r,may:q}) if
                x==y && l==r && p.possible()==q.possible()),
        _=>super::ways::same_action(t,a,b),
    }
}

/// Distinct points can occupy one painted dot. Give their reasons
/// a common order while the visits are still available.
pub(super) fn place(t:&Table,work:&Work,ways:&Occurrences,drawn:&super::graph_lines::lines::Drawn,
                    marks:&mut[Mark],visits:&BTreeMap<(Key,Option<Point>),usize>) {
    let mut dots=BTreeMap::<_,Vec<usize>>::new();
    for (i,d) in drawn.dots.iter().enumerate() {
        dots.entry((d.row,d.lane)).or_default().push(i);
    }
    for indices in dots.values() {
        let written=Mark::written(indices.iter().map(|&i|&marks[i]));
        if written.len()<2 {continue}
        let at=|r:&Reason|visits.get(&(r.fact,r.jump)).copied();
        let order=steps(t,work,ways,&written,at).into_iter().enumerate().map(|(position,(i,n))| {
            let r=written[i];
            (r.occurrence(),(position,n))
        }).collect::<BTreeMap<_,_>>();
        for &i in indices {
            let mark=&mut marks[i];
            for r in &mark.causes {
                let key=r.occurrence();
                if let Some(&step)=order.get(&key) {mark.order.insert(key,step);}
            }
        }
    }
}

fn steps(t:&Table,work:&Work,ways:&Occurrences,written:&[&Reason],at:impl Fn(&Reason)->Option<usize>)->Vec<(usize,usize)> {
    let why=|i:usize|written[i];
    let ranks:Vec<_>=written.iter().map(|r|at(r)).collect();
    let preceding=work.preceding(&ranks);
    // Number successive occurrences on a path, independently of
    // how many alternatives can witness each occurrence.
    let mut serial=vec![0;written.len()];
    let mut walk:Vec<_>=(0..written.len()).collect();
    walk.sort_by_key(|&i|ranks[i]);
    for &i in &walk {
        for &j in &preceding[i] {
            if super::ways::repeats(t,why(i),why(j)) {
                serial[i]=serial[i].max(serial[j]+1);
            }
        }
    }
    let step=|i:usize|(i,serial[i]);
    let mut groups=Vec::<Vec<usize>>::new();
    let mut group=Vec::new();
    for i in 0..written.len() {
        let g=groups.iter().position(|xs|xs.iter().any(|&j|serial[i]==serial[j] &&
            (together(t,why(j),why(i)) || ways.linked(why(j),why(i)) || ways.linked(why(i),why(j))))).unwrap_or_else(||{
            groups.push(vec![]);
            groups.len()-1
        });
        groups[g].push(i);
        group.push(g);
    }
    // The incoming value is evaluated before Drop. Keep a
    // conditional receipt and its consequence adjacent.
    for g in &mut groups {g.sort_by_key(|&i|ways.consequence(why(i)));}
    let mut edges=Vec::new();
    for (i,before) in preceding.iter().enumerate() {
        for &j in before {
            if group[i]!=group[j] {edges.push((group[j],group[i]));}
        }
    }
    // The release is after the last use even at the same
    // instruction. A certain release also covers alternative uses.
    for i in 0..written.len() {
        let r=why(i);
        let Key::End(end)=r.fact else {continue};
        let loan=t.relations.ends[end].loan;
        if r.way.is_some() && t.made_again(loan,r.at) {continue}
        for j in 0..written.len() {
            let q=why(j);
            if r.data.possible() && ranks[i]!=ranks[j] {continue}
            if group[i]==group[j] || preceding[j].contains(&i) ||
                matches!(q.fact,Key::End(_)) || exit(q) {continue}
            let at=At::Before(t.takes_effect(q.at));
            if t.flow.loans(at).iter().any(|l|l.id==loan) {
                edges.push((group[j],group[i]));
            }
        }
    }
    let order=rows::order(groups.len(),&edges);
    if order.len()!=groups.len() {
        // When different paths interleave groups, retain the
        // individual steps and respect the order on each path.
        return walk.into_iter().map(step).collect()
    }
    order.into_iter().flat_map(|g|groups[g].iter().copied().map(step)).collect()
}
