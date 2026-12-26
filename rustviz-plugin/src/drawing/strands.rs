//! The outside strand belongs to the *reference*. Its geometry can run
//! past a reassignment, or alongside several lanes. A claim about its
//! target has to hold on every active stretch that the pointer covers.
use super::{explain,graph_lines::{lines::Drawn,strokes},ledger::*,plan::{Line,Section}};
use crate::checker::{Slot,Table};
use rustviz_words::{Stretch,State};
use std::collections::{BTreeMap,BTreeSet};

/// Sweep the pieces of the *same column*. Split the outside strand
/// where the common answer changes, keeping all its supporting points.
pub(super) fn sections(t:&Table,s:Slot,d:&Drawn,lines:&[Vec<Line>],row:&impl Fn(&crate::checker::Taken)->usize) -> Vec<Section> {
    if t.vars[s].ty.reference.is_none() {return vec![];}
    let mut edges=BTreeMap::<usize,Vec<(bool,usize,usize)>>::new();
    for (i,p) in d.pieces.iter().enumerate().filter(|(_,p)|strokes::bracketed(p)) {
        for (j,(a,b)) in strokes::stretches(d,p).into_iter().enumerate() {
            if a>=b {continue;}
            edges.entry(a).or_default().push((true,i,j));
            edges.entry(b).or_default().push((false,i,j));
        }
    }
    let mut out=Vec::<Section>::new();
    let mut active=BTreeSet::new();
    let mut cuts=edges.into_iter().peekable();
    while let Some((above,changes))=cuts.next() {
        for (start,i,j) in changes {
            if start {active.insert((i,j));} else {active.remove(&(i,j));}
        }
        let Some(&(below,_))=cuts.peek() else {break};
        if active.is_empty() {continue;}
        let all=||active.iter().map(|&(i,j)|&lines[i][j]);
        let point=Line::point;
        let mut points=all().filter(|l|matches!(l.stretch,Stretch::Here(_))).map(point).collect::<BTreeSet<_>>();
        let stretch=if points.is_empty() {
            points.extend(all().map(point));
            if all().any(|l|matches!(l.stretch,Stretch::Inside {..})) {
                Stretch::Inside {above,below}
            } else {Stretch::Elsewhere}
        } else {
            let mut states=points.iter().map(|&at|explain::reference(t,t.evaluation(s,at),at,row));
            let first=states.next().unwrap();
            let same=states.all(|x|x==first);
            let common=if same {first}
                else if points.iter().any(|&at|!t.flow.certainty(&t.graph,t.evaluation(s,at),at).whole()) {
                    let inputs=points.iter().copied().collect::<Vec<_>>();
                    let f=inputs.iter().find_map(|&at|t.value_choice(t.evaluation(s,at),&inputs)).unwrap();
                    State::Empty {what:explain::name(t,s),may:rustviz_words::Certainty::Possible(f)}
                } else {explain::held(t,s)};
            Stretch::Here(common)
        };
        let key=|above|Key::Strand {slot:s,above,below};
        if let Some(prev)=out.last_mut().filter(|p|p.below==above && p.line.stretch==stretch) {
            prev.below=below;
            prev.points.extend(points);
            prev.line.site.fact=key(prev.above);
        } else {
            let first=points.first().unwrap();
            let (n,e)=(t.graph.point(*first),first.way());
            let site=evidence(t,key(above),n,e);
            out.push(Section {above,below,line:Line {site,stretch},points});
        }
    }
    out
}
