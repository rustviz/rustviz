//! The lifetime of an unnamed place in the source. Operand counts
//! describe a route through the MIR, not a reason to draw a column.
use super::*;

#[derive(Clone, Copy, Debug, Serialize)]
pub(crate) enum Lifetime {
    Drop { at:Point },
    Keeper { at:Point,loan:usize,chain:usize },
}

#[derive(Default, Debug, Serialize)]
pub(crate) struct Temporaries {
    pub life:BTreeMap<Slot,Lifetime>,
    /// Loans still in force at an entrance, regardless of which value
    /// holds the reference there. Also used for a change of borrower.
    pub across:BTreeSet<usize>,
}

impl Temporaries {
    pub fn hidden(&self,v:&Variable) -> bool {
        v.temporary() && !self.life.contains_key(&v.root())
    }
}

pub(super) fn analyze(g:&Graph,vars:&[Variable], source:&BodySource, drops:&BTreeMap<Point,Destruction>,
                      borrows:&[Borrow], flow:&Flow, relations:&Relations) -> Temporaries {
    let mut needed=Temporaries::default();
    for (&at,drop) in drops {
        let root=vars[drop.place].root();
        let v=&vars[root];
        if v.temporary() && v.ty.needs_drop && drop.frequency!=Frequency::Never {
            // Prefer the drop of this value to a preceding replacement
            // of one field. A closure can overwrite a captured reference's
            // pointee and still have a destructor for the closure itself.
            let own=|d:&Destruction| d.place==root && !d.replaced;
            let proof=needed.life.entry(root).or_insert(Lifetime::Drop {at});
            if let Lifetime::Drop{at:previous}=proof {
                if own(drop) && !own(&drops[previous]) {*previous=at;}
            }
        }
    }
    for entrance in source.ops.entrances(g) {
        let at=g.point(entrance);
        for force in flow.loans(entrance) {
            let loan=force.id;
            needed.across.insert(loan);
            let b=&borrows[loan];
            if b.guard.is_some() || vars[b.place].temporary() {continue}
            let mut keepers=relations.kept[at].iter().filter(|k|k.loan==loan);
            let Some(holder)=keepers.next() else {continue};
            if !vars[holder.by].temporary() || vars[holder.by].guard_of.is_some() || keepers.next().is_some() {continue}
            needed.life.entry(holder.by).or_insert(Lifetime::Keeper {at,loan,chain:holder.chain});
        }
    }
    needed
}
