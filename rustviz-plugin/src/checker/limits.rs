//! An ending is a change of state **on an edge**. Index the endings
//! reachable while a loan remains in force. A joined line can name a
//! last point only when all its ways have that same ending.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Mode { Shared, Exclusive, Reserved, Fixed }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Limit {
    pub loan: usize,
    pub mode: Mode,
    pub by: Vec<Slot>,
    /// At least one named binding keeps the restriction in force
    /// without necessarily holding the borrowed reference.
    pub indirect: bool,
    /// Index into Relations.ends, unique even when two arms end on one row.
    pub end: Option<usize>,
}

/// The borrow of a capture is made in a different body. Shared
/// reborrows through a shared receiver have no local BorrowIndex.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum SharedAccess {
    Environment(Vec<Slot>),
    LentTo(rustviz_words::NonEmpty<Slot>),
    Possible { by:Slot, choice:rustviz_words::Fork },
}

impl Variable {
    /// The shared origin describes an already read-only place. A
    /// mutable static permits unsafe access without a local conflict.
    fn shared_place(&self, slot:Slot)->Option<Slot> {
        if self.writable {return None}
        if self.in_static() {
            return Some(self.written.unwrap_or(slot));
        }
        (self.behind_ref==Some(How::Shared) && (self.field || self.captured==Some(slot))).then_some(slot)
    }
}

impl Borrow {
    /// Identify a named lender across stores. Two arms can issue
    /// different loans from the same place, including two addresses
    /// of one static. Restrictions still require their own evidence.
    pub(super) fn origin(&self,vars:&[Variable])->Option<Slot> {
        if self.source!=Source::Reference {return None}
        self.shared_lender(vars).or_else(||(!vars[self.place].temporary()).then_some(self.place))
    }

    pub(super) fn shared_lender(&self, vars:&[Variable])->Option<Slot> {
        if self.tracked || self.source!=Source::Reference || self.how!=Some(How::Shared) {return None}
        vars[self.place].shared_place(self.place)
    }
}

/// A unique address is a claim about this use of the reference.
/// A stored address alone cannot exclude a second lender kept in
/// force through the same outer lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Referent {
    Known(Slot),
    Several,
    Unknown,
}
impl Referent {
    pub fn one(self) -> Option<Slot> {
        if let Self::Known(s)=self {Some(s)} else {None}
    }
}

/// The loss that explains the restriction on a whole place. Keep
/// separate causes for parts taken on different lines. State::lost
/// keeps all reaching moves, including those of other parts.
pub(crate) struct Movement {
    pub possible: bool,
    pub partial: bool,
    pub by_lines: BTreeMap<BTreeSet<usize>, Vec<Slot>>,
}

/// The state *and* the evidence needed to say why. No changes to an
/// expression, its type, or the captures in the surrounding function.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct State {
    pub value: Value,
    /// While the guard is evaluated the name denotes the referent
    /// of this loan. The arm's own storage can still be absent.
    pub guard: Option<usize>,
    pub lost: Vec<Taken>,
    pub limits: Vec<Limit>,
    pub carries: Vec<usize>,
    pub shared: Option<SharedAccess>,
    /// Stored references whose original path has since been rebound.
    former: BTreeSet<usize>,
    pub blocked: Vec<(usize, Point)>,
    pub target: Referent,
    pub writable: bool,
    pub readable: bool,
    pub movable: bool,
    pub assignable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct EndReason {
    /// The last bindings on the live-origin chain before the end, in written
    /// order. The terminal carrier itself may be an operand temporary.
    pub last: Vec<Slot>,
    /// True only when EVERY live carrier of the loan at `r.at` is traced to
    /// named binding(s) in `last` (no independent unnamed carrier beside them).
    pub all_named: bool,
    pub unused_after: bool,
    /// The place whose destructor requires the origin. A reference
    /// obtained by looking inside this value need not outlive it.
    pub drop: Option<Slot>,
    pub visible: bool,
    /// Only a borrow-checker edge carries the loan from its issue to
    /// this release. Its restriction is real, but a transfer of the
    /// reference along the drawn path would need an ordinary edge.
    #[serde(skip_serializing_if="std::ops::Not::not")]
    pub checked_only:bool,
    /// Another edge into the same arm on which this release is
    /// absent. The release then belongs to the choice itself.
    #[serde(skip_serializing_if="Option::is_none")]
    pub missing_on:Option<Way>,
    /// Other loans of this place that reach the next gap on this exit.
    pub continuing: BTreeSet<usize>,
}

impl EndReason {
    /// The variable(s) (in written order) whose last use ends the loan here,
    /// only when every live carrier of the loan at `r.at` is traced to them
    /// and none of them is used afterwards.
    pub fn named(&self,t:&Table)->Option<&[Slot]> {
        (!self.last.is_empty() && self.all_named && self.unused_after && self.drop.is_none()
            && self.last.iter().all(|&l| !t.vars[l].temporary())).then_some(self.last.as_slice())
    }
}

/// A notice about reads during a reservation does not explain
/// when the active loan ends. A loan confined to an invocation
/// has no separate release on the page. Name a return only when
/// the invocation can actually return on the borrowing path.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum CallLimit {
    Reservation,
    Within { call:Point, returns:bool },
}

pub(crate) struct Limits {
    /// The compiler's RefForGuard local for each guarded binding.
    guards:BTreeMap<Slot,Slot>,
    pub(super) certain: Vec<Rc<intervals::Must>>,
    pub ends: Vec<EndReason>,
    pub calls:BTreeMap<usize,CallLimit>,
    pub future: Vec<BTreeMap<usize, BTreeSet<usize>>>,
    pub by: Vec<Rc<BTreeMap<usize,BTreeSet<Slot>>>>,
}

fn binder(v: &Variable) -> bool {
    matches!(v.storage, Storage::Argument | Storage::Binding | Storage::Static)
}

/// A joined gap can receive a loan solely from a different arm. It
/// cannot explain a continuing restriction on this exit. Follow each
/// other loan while rustc keeps it in force, up to the first written
/// gaps. A later issue on a new iteration starts a different interval.
fn continuing(g:&Graph,source:&BodySource,steps:&[Step],flow:&Flow,loans:&[Borrow],r:&Release)
    ->BTreeSet<usize>
{
    let mut here=BTreeSet::new();
    let Some(edge)=r.edge.filter(|&e|source.visible(e)) else {return here};
    for other in &flow.along[edge] {
        let id=other.id;
        if loans[id].place!=loans[r.loan].place {continue;}
        if source.ops.separates(edge) {here.insert(id);continue;}
        let mut reached=BTreeSet::new();
        g.through([g.edges[edge].to],Direction::Forward,|e| {
            if steps[g.edges[e].from].loan==Some(id) || !flow.along[e].iter().any(|l|l.id==id) {return false}
            if source.ops.separates(e) {
                reached.extend(source.following(e));
                return false
            }
            true
        }, |_|true);
        if reached==*source.following(edge) {here.insert(id);}
    }
    here
}

pub(super) fn analyze(g: &Graph, vars: &[Variable], steps: &[Step], borrows: &[Borrow],
                      flow: &Flow, rel: &Relations, drops: &BTreeMap<Point,Destruction>, routes:&Routes,
                      temporaries:&Temporaries,source:&BodySource) -> Limits {
    // Track, for each live (loan, carrier_root) pair, which named binding(s)
    // directly hold the loan or handed it into an unnamed operand temporary
    // within the current operation. Crossing a statement boundary or loop
    // back-edge clears temporary provenance: a carrier that survives past the
    // operation that created it is its own unnamed holder, never a later
    // attribution for an earlier or dead binding.
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Holder {
        Named(BTreeSet<Slot>),
        Unnamed,
    }
    impl Holder {
        fn join(&mut self, other: &Self) {
            match (self, other) {
                (Self::Named(a), Self::Named(b)) => a.extend(b),
                (s, _) => *s = Self::Unnamed,
            }
        }
    }
    type Provenance = BTreeMap<(usize, Slot), Holder>;
    let mut in_prov: Vec<Rc<Provenance>> = vec![Rc::new(Provenance::new()); g.nodes.len()];
    let mut out_prov: Vec<Rc<Provenance>> = vec![Rc::new(Provenance::new()); g.nodes.len()];
    let mut queued = vec![true; g.nodes.len()];
    let mut queue = std::collections::VecDeque::from(g.order.clone());
    while let Some(n) = queue.pop_front() {
        crate::checker::budget::Work::Graph.charge(1);
        queued[n] = false;
        let mut entry = Provenance::new();
        for &e in &g.nodes[n].before {
            let edge = g.edges[e];
            let reset = edge.again
                || source.ops.enclosing[edge.from] != source.ops.enclosing[edge.to];
            for (&key, holder) in out_prov[edge.from].iter() {
                let incoming = if reset && !binder(&vars[key.1]) {
                    Holder::Unnamed
                } else {
                    holder.clone()
                };
                entry.entry(key).and_modify(|cur| cur.join(&incoming)).or_insert(incoming);
            }
        }
        let mut state = entry.clone();
        let live = |id| flow.borrows[n].iter().any(|b| b.id == id) ||
            rel.kept[n].iter().any(|k| k.loan == id);
        state.retain(|&(loan, _), _| live(loan));
        for k in rel.reasons(n) {
            if binder(&vars[k.by]) {
                state.insert((k.loan, k.by), Holder::Named(BTreeSet::from([k.by])));
            } else {
                state.entry((k.loan, k.by)).or_insert(Holder::Unnamed);
            }
        }
        if let Some(dst) = steps[n].dest() {
            let target = vars[dst].root();
            if !binder(&vars[target]) {
                let whole = dst == target;
                if whole {
                    state.retain(|&(_, c), _| c != target);
                }
                let mut fed: BTreeMap<usize, Holder> = BTreeMap::new();
                for k in rel.reasons(n) {
                    let is_input = steps[n].uses.iter().any(|u| {
                        matches!(u.op, Operation::Move | Operation::Copy | Operation::Borrow | Operation::Read | Operation::Address | Operation::Inspect)
                            && vars[u.slot].root() == k.by
                    });
                    if !is_input { continue; }
                    let h = if binder(&vars[k.by]) {
                        Holder::Named(BTreeSet::from([k.by]))
                    } else {
                        entry.get(&(k.loan, k.by)).cloned().unwrap_or(Holder::Unnamed)
                    };
                    fed.entry(k.loan).and_modify(|cur| cur.join(&h)).or_insert(h);
                }
                for (loan, h) in fed {
                    if whole {
                        state.insert((loan, target), h);
                    } else {
                        state.entry((loan, target)).and_modify(|cur| cur.join(&h)).or_insert(h);
                    }
                }
                if let Some(loan) = steps[n].loan {
                    state.insert((loan, target), Holder::Unnamed);
                }
            } else {
                // Reassigning a named binding within the same enclosing
                // statement can tie newly assigned loan(s) by NLL to an
                // already-created operand temporary of that binding (e.g. a
                // reserved two-phase receiver). Propagate `target` as
                // provenance for those loans on same-statement temporaries
                // already derived from `target`.
                let derived: Vec<Slot> = entry.iter()
                    .filter(|&(&(_, c), h)| !binder(&vars[c]) && matches!(h, Holder::Named(s) if s.contains(&target)))
                    .map(|(&(_, c), _)| c)
                    .collect();
                for &loan in &rel.assigned[n] {
                    let h = Holder::Named(BTreeSet::from([target]));
                    for &c in &derived {
                        state.entry((loan, c)).and_modify(|cur| cur.join(&h)).or_insert_with(|| h.clone());
                    }
                }
            }
        }
        if *in_prov[n] != entry {
            in_prov[n] = Rc::new(entry);
        }
        if *out_prov[n] != state {
            out_prov[n] = Rc::new(state);
            for &e in &g.nodes[n].after {
                let q = g.edges[e].to;
                if !std::mem::replace(&mut queued[q], true) { queue.push_back(q); }
            }
        }
    }
    let resolved_last = |r: &Release| -> (Vec<Slot>, bool) {
        let mut direct = BTreeSet::new();
        let mut temps = Vec::new();
        for k in rel.reasons(r.at) {
            if k.loan != r.loan { continue; }
            if binder(&vars[k.by]) {
                direct.insert(k.by);
            } else {
                temps.push(k.by);
            }
        }
        let mut all_owners = direct.clone();
        let mut all_named = !direct.is_empty() || !temps.is_empty();
        for &c in &temps {
            if let Some(Holder::Named(owners)) = in_prov[r.at].get(&(r.loan, c)) {
                all_owners.extend(owners);
            } else {
                all_named = false;
            }
        }
        let ordered = |set: BTreeSet<Slot>| -> Vec<Slot> {
            let mut v: Vec<Slot> = set.into_iter().collect();
            v.sort_by_key(|&s| (source.order(&vars[s]), s));
            v
        };
        if all_named {
            (ordered(all_owners), true)
        } else if !direct.is_empty() {
            (ordered(direct), false)
        } else {
            (Vec::new(), false)
        }
    };
    let end_last: Vec<(Option<Slot>, Vec<Slot>, bool)> = rel.ends.iter().map(|r| {
        let id = r.loan;
        // The checker can keep an opaque value live for a drop that
        // vanishes after its type is revealed. That value is still
        // the final carrier. Only a surviving drop can be promised.
        let checked = drops.get(&r.at).filter(|d|
            rel.reasons(r.at).any(|k| k.loan == id && k.for_drop && k.by == vars[d.place].root()));
        let drop = checked.filter(|d| d.frequency != Frequency::Never).map(|d| d.place);
        let (last, all_named) = match checked {
            Some(d) => (vec![d.place], true),
            None => resolved_last(r),
        };
        (drop, last, all_named)
    }).collect();
    // A fresh value in r can make r live later even though its current
    // value isn't live. For "r isn't used after this" ask about the name,
    // including later assignments. Keep the answer on each successor.
    let candidate: BTreeSet<_> = end_last.iter().flat_map(|(_, l, _)| l.iter().copied()).collect();
    let later = g.solve(Direction::Backward, BTreeSet::<Slot>::new(), |a,b| a.extend(b),
        |n, seen| {
            if steps[n].form == Form::Check { return; }
            for u in &steps[n].uses {
                if matches!(u.op, Operation::Begin | Operation::Close | Operation::Mention | Operation::Check | Operation::Drop) { continue; }
                let root = vars[u.slot].root();
                if candidate.contains(&root) && !seen.contains(&root) { Rc::make_mut(seen).insert(root); }
            }
        });
    let mut future = vec![BTreeMap::<usize, BTreeSet<usize>>::new();g.nodes.len()];
    // A release can describe the entrance only if every incoming
    // edge can end this loan. A loan on some histories of one edge
    // is still a possible end there. The edge decides the position,
    // the set of histories decides certainty.
    let mut approaches=vec![Vec::new();source.arms.len()];
    for e in 0..g.edges.len() {
        for a in source.entered_arms(g,e) {approaches[a].push(e);}
    }
    let losses=rel.ends.iter().filter_map(|r|Some((r.edge?,r.loan))).collect::<BTreeSet<_>>();
    let mut ends = Vec::new();
    for ((i, r), (drop, last, all_named)) in rel.ends.iter().enumerate().zip(end_last) {
        let id = r.loan;
        let unused_after = r.edge.is_none_or(|e| last.iter().all(|s| !later[g.edges[e].to].contains(s)));
        let visible=source.release(r);
        let continuing=continuing(g,source,steps,flow,borrows,r);
        let mut checked_only=borrows[id].tracked;
        if borrows[id].tracked {
            g.through([r.at],Direction::Backward, |e| flow.along[e].iter().any(|l| l.id==id), |n| {
                future[n].entry(id).or_default().insert(i);
                let made=steps[n].loan==Some(id);
                if made {checked_only=false;}
                !made
            });
        }
        let missing_on=r.edge.filter(|_|!r.certain).and_then(|e| {
            let incoming=&approaches[source.entered_arm(g,e)?];
            if incoming.len()<2 || source.entrance_piece(g,e).is_none() {return None}
            incoming.iter().copied().find(|&way|!losses.contains(&(way,id)))
        });
        ends.push(EndReason {last,all_named,unused_after,drop,visible,continuing,checked_only,missing_on});
    }
    // A two-phase reservation is worth distinguishing only if the
    // interval before activation actually includes a read of the place.
    let mut read_during=BTreeSet::new();
    for (n,step) in steps.iter().enumerate().filter(|(_,s)| !s.check()) {
        for l in flow.borrows[n].iter().filter(|l| !l.active) {
            if step.uses.iter().any(|u| matches!(u.op,Operation::Copy|Operation::Read|Operation::Borrow|Operation::Inspect)
                && flow.conflicts(u.slot,l.id)) { read_during.insert(l.id); }
        }
    }
    let mut calls=BTreeMap::new();
    let mut endpoints=vec![Vec::new();borrows.len()];
    for e in &rel.ends { endpoints[e.loan].push(e); }
    for loan in borrows {
        let v=&vars[loan.place];
        if read_during.contains(&loan.id) && loan.two_phase && loan.activation.is_some() &&
            v.behind_ref.is_none() && v.ty.regions.is_empty() {
            calls.insert(loan.id,CallLimit::Reservation);
            continue;
        }
        let Some(at)=g.id(loan.made) else { continue };
        let Some(Sink::Call(n))=routes.result(at) else { continue };
        let same=|to:Point| n==to || source.together(n,to) && steps[to].call.is_some();
        let ends=&endpoints[loan.id];
        if !ends.is_empty() && ends.iter().all(|r|r.certain && same(r.at) && !rel.assigned[r.at].contains(&loan.id)) {
            // A macro may pass a value first to a formatter and
            // finally to a call with no ordinary continuation.
            let returns=|p:Point|steps[p].form==Form::Call;
            calls.insert(loan.id,CallLimit::Within {
                call:n,returns:returns(n) && ends.iter().all(|r|returns(r.at)),
            });
        }
    }
    // A back arrow needs the last binding on the way *in*. A live
    // restriction needs the actual carriers at the point. Through a
    // scratch value, take the first identifiable holder at the other
    // end of that same live-origin chain. Do not cross a kill or the
    // next issue of this loan on another iteration.
    type Carriers = BTreeMap<usize, BTreeSet<Slot>>;
    let by = g.solve(Direction::Backward, Carriers::new(),
        |a,b| { for (l,set) in b { a.entry(*l).or_default().extend(set); } },
        |n, outward| {
            let mut here=Carriers::new();
            for k in rel.reasons(n) {
                let v=&vars[k.by];
                if binder(v) || v.storage==Storage::Return || v.temporary() &&
                    (!temporaries.hidden(v) || v.generated==Written::For) {
                    here.entry(k.loan).or_default().insert(k.by);
                }
            }
            for (&id,holders) in outward.iter() {
                if !here.contains_key(&id) && steps[n].loan!=Some(id) &&
                    flow.borrows[n].iter().any(|x|x.id==id) {
                    here.insert(id,holders.clone());
                }
            }
            if here!=**outward { *outward=Rc::new(here); }
        });
    let guards=vars.iter().enumerate().filter_map(|(s,v)|v.guard_of.map(|l|(l.index(),s))).collect();
    Limits { certain:intervals::certain(g,flow,steps,borrows), ends, future, by,calls,guards }
}

impl Table {
    /// The last holder stops at the choice if the loan is lost on
    /// this edge and survives a sibling. Its value must have reached
    /// the choice. A subsequent conflicting write on the unused way
    /// ends the stroke just as a last use on the other way would.
    pub fn stops_at_choice(&self,i:usize,after:&Interval)->bool {
        let r=&self.relations.ends[i];
        // Tenure is about this value. A later declaration or write
        // to the same name can prevent "isn't used after this" but
        // cannot keep the present value on this outgoing edge.
        !r.certain && self.limits.ends[i].drop.is_none() && r.edge.is_some() &&
            after.tenure!=Tenure::Within && after.state.blocked.is_empty()
    }

    /// The same code makes this borrow again further on. Another pass
    /// made the one that ends here.
    pub fn made_again(&self,loan:usize,at:Point)->bool {
        let (to,made)=(self.graph.at(at),self.borrows[loan].made);
        to.block==made.block && to.statement_index<made.statement_index
    }

    /// A borrow can be reserved while its call's arguments are still
    /// evaluated. It takes effect with the call.
    pub fn takes_effect(&self,n:Point)->Point {
        self.steps.get(n).and_then(|s|self.graph.id(self.borrows[s.loan?].activation?)).unwrap_or(n)
    }

    /// A loop's test makes this loan and loses it on its own way out.
    /// The code behind the loop never sees such a loan.
    pub fn ends_in_its_test(&self,i:usize)->bool {
        let r=&self.relations.ends[i];
        let test=|n:Point|self.source.sites[n].test_of;
        let (Some(e),Some(made))=(r.edge,self.graph.id(self.borrows[r.loan].made)) else {return false};
        let here=test(self.graph.edges[e].from);
        here.is_some() && here==test(made)
    }

    /// StorageLive precedes evaluation of an initializer. An early
    /// exit may free that storage without ever entering the binding.
    /// A declaration without an initializer creates its name at once.
    pub fn in_scope(&self,s:Slot,at:At)->bool {
        if self.vars[s].incoming_static() {return !self.vars[s].static_address()}
        let root=self.vars[s].root();
        let v=self.flow.certainty(&self.graph,root,at);
        v.stored && (v.ever || self.source.bindings.get(&root).is_some_and(|b|b.uninitialized))
    }

    /// A single StorageDead can close storage on several returns.
    /// Entering the binding is a property of each incoming jump, just
    /// like ownership of the value passed to a shared Drop instruction.
    /// None denotes an instruction outside a shared cleanup.
    pub fn scope_visits(&self,s:Slot,n:Point)->Option<impl Iterator<Item=Option<Point>> + '_> {
        Some(self.source.cleanup.get(&n)?.iter().filter_map(move |(&jump,inputs)|
            inputs.iter().any(|&at|self.in_scope(s,at)).then_some(jump)))
    }

    pub fn scope_name(&self,s:Slot)->Option<rustviz_words::ScopedName> {
        let v=&self.vars[s];
        if v.static_def.is_some() || v.parent.is_some() {return None;}
        rustviz_words::ScopedName::local(v.name.clone())
    }

    /// A reference line ends at its last use. The binding of a
    /// container has its own scope even after an invalidation makes
    /// a reference inside it unusable.
    pub fn scope_end(&self,s:Slot,at:At)->Option<rustviz_words::ScopedName> {
        if self.vars[s].ty.reference.is_some() || !self.in_scope(s,at) {return None;}
        self.scope_name(s)
    }

    fn common_end(&self,n:Point,loan:usize)->Option<usize> {
        let exits=self.limits.future[n].get(&loan)?;
        let i=*exits.first()?;
        let r=&self.relations.ends[i];
        (r.certain && exits.iter().all(|&j|self.relations.ends[j].at==r.at)).then_some(i)
    }

    /// Every continuation must end this restriction at the same
    /// destructor. Placement can still give it several printed rows.
    pub fn carrier_drop(&self,n:Point,loan:usize)->Option<(Slot,usize)> {
        let i=self.common_end(n,loan)?;
        let owner=self.limits.ends[i].drop?;
        let at=self.relations.ends[i].at;
        let sites=self.cleanup.iter().filter(|c|c.at==at);
        let mut values=sites.clone().filter_map(|c|c.value());
        if values.all(|(s,_)|s==owner) {return Some((owner,i))}

        // Rustc checks the type of the entire product. A partial move
        // can leave only a field to run its destructor. To promise a
        // particular field, follow this loan to the same surviving
        // value on every entrance, including a replacement.
        let lender=self.borrows[loan].origin(&self.vars)?;
        let history=self.reaching.get(&self.graph,At::Before(at));
        let mut entrances=BTreeSet::new();
        let mut found=BTreeSet::new();
        let mut field=None;
        for c in sites {
            entrances.insert(c.jump);
            let Some((s,Frequency::Always))=c.value() else {continue};
            let key=&self.vars[s].key;
            if history.required(key,lender) && history.contents(key).any(|r|
                r.loan==loan && r.current && r.invalidated.is_none()) {
                if field.replace(s).is_some_and(|old|old!=s) {return None}
                found.insert(c.jump);
            }
        }
        (found==entrances).then_some((field?,i))
    }

    pub fn limits(&self, place: Slot, at: At) -> impl Iterator<Item=Limit> + '_ {
        let n=self.graph.point(at);
        self.flow.loans(at).iter().filter_map(move |force| {
            let loan = force.id;
            if !self.flow.conflicts(place, loan) { return None; }
            let b = &self.borrows[loan];
            let mode = match b.how {
                None if b.guard == Some(Guard::Shallow) &&
                    self.vars[place].key.projection.len() > self.vars[b.place].key.projection.len() => return None,
                None => Mode::Fixed,
                Some(How::Shared) => Mode::Shared,
                Some(How::Mutable) if !force.active => Mode::Reserved,
                Some(How::Mutable) => Mode::Exclusive,
            };
            let end = self.common_end(n,loan);
            let by = self.limits.by[n].get(&loan).into_iter().flatten().copied().collect::<Vec<_>>();
            let indirect = self.routes.shared_again.contains_key(&loan) ||
                self.relations.tied[n].iter().any(|k| k.loan==loan && by.contains(&k.by)) ||
                by.iter().any(|&s| {
                    // The origin in an aggregate's type can be live for
                    // a sibling after its reference field has moved.
                    self.flow.certainty(&self.graph,s,at).partial &&
                        !self.reaching.get(&self.graph,at).contents(&self.vars[s].key)
                            .any(|r|r.loan==loan && !r.detached)
                });
            Some(Limit { loan, mode, end, by, indirect })
        })
    }

    pub fn referent(&self, s:Slot, at:At) -> Referent {
        let v=&self.vars[s];
        let history=self.reaching.get(&self.graph,at);
        let stored=history.target(&v.key);
        if let Some(outer)=v.ty.outer {
            let n=self.graph.point(at);
            let mut lender=stored;
            for k in self.relations.reasons(n) {
                if !k.possible_target || k.by!=v.root() || self.relations.chains[k.chain].region!=outer {continue;}
                let issued=&self.borrows[k.loan];
                if issued.source!=Source::Reference || !issued.tracked {continue;}
                if lender.is_some_and(|p|p!=issued.place) {return Referent::Several;}
                lender=Some(issued.place);
            }
        }
        stored.map_or(Referent::Unknown,Referent::Known)
    }

    /// Loan inputs the signature couples to a single call result.
    /// A union of alternative arguments would overstate its sources.
    fn supplied(&self,n:Point)->Option<Vec<usize>> {
        let dst=&self.vars[self.steps[n].dest()?].key;
        let result=self.reaching.after(n);
        let mut inputs=vec![];
        for &id in &self.relations.assigned[n] {
            let b=&self.borrows[id];
            if b.source!=Source::Reference || self.vars[b.place].temporary() {continue}
            if b.tracked {
                if !self.limits.certain[n].contains(id) {return None}
            } else {
                // Reborrowing through a shared reference need not
                // introduce a BorrowSet loan. Require the actual input
                // to have this definition on every incoming way.
                let history=self.reaching.get(&self.graph,At::Before(n));
                if !self.steps[n].inputs().any(|u|{
                    let key=&self.vars[u.slot].key;
                    let mut defs=history.contents(key).filter(|r|r.definition && &r.in_place==key).peekable();
                    defs.peek().is_some() && defs.all(|r|r.loan==id && r.current && r.invalidated.is_none())
                }) {continue}
            }
            // Two loans can be live through unrelated references
            // even if the call receives only one on each path.
            if !result.required(dst,b.origin(&self.vars)?) {return None}
            inputs.push(id);
        }
        Some(inputs)
    }

    pub fn supplied_loans(&self,n:Point)->Vec<rustviz_words::Loan> {
        self.supplied(n).into_iter().flatten().filter_map(|id|self.loan(id)).collect()
    }

    /// Live origins of one stored value. The address may be unknown
    /// even though the reference keeps several loans in force. Only
    /// report those together if one call requires all of them.
    fn one_result(&self,history:&history::History,n:Point,v:&Variable,state:&State)->Vec<usize> {
        let mut defs=history.contents(&v.key).filter(|r|r.definition && r.in_place==v.key);
        let Some(call)=defs.next().and_then(|r|r.call) else {return vec![]};
        if !defs.all(|r|r.call==Some(call)) {return vec![]}
        let ids=self.supplied(call).unwrap_or_default();
        if ids.iter().all(|&id|state.carries.contains(&id) && !state.former.contains(&id) &&
            (!self.borrows[id].tracked || self.limits.certain[n].contains(id)) &&
            self.relations.holders(n,id).any(|h|h==v.root())) {ids} else {vec![]}
    }

    pub fn lenders(&self,s:Slot,at:At,state:&State)->Vec<rustviz_words::Loan> {
        if state.carries.is_empty() {return vec![]}
        let v=&self.vars[s];

        let n=self.graph.point(at);
        let history=self.reaching.get(&self.graph,at);
        let mut names=Vec::<rustviz_words::Loan>::new();
        // An unknown caller address, even if only one local loan
        // reaches the join, is another possible value of a reference.
        let ids=if v.ty.reference.is_some() {
            self.one_result(history,n,v,state)
        } else {state.carries.clone()};
        for id in ids {
            let b=&self.borrows[id];
            if b.source!=Source::Reference || b.place==s || self.vars[b.place].temporary() ||
                !self.relations.holders(n,id).any(|h|h==v.root()) {continue;}
            if state.former.contains(&id) {
                if v.ty.reference.is_some() {return vec![]}
                continue;
            }
            // A list of lenders asserts that all of them reach
            // this value on every incoming path. A mixture of
            // alternatives cannot support that list.
            if v.ty.reference.is_none() && !b.origin(&self.vars).is_some_and(|p|history.required(&v.key,p)) {
                return vec![]
            }
            if let Some(loan)=self.loan(id) {
                if !names.iter().any(|l|l.what()==loan.what()) {names.push(loan);}
            }
        }
        if v.ty.reference.is_none() && state.target==Referent::Several {names.clear();}
        names
    }

    fn shared_access(&self, place:Slot, at:At) -> Option<SharedAccess> {
        let v=&self.vars[place];
        let environment=v.captured==Some(place) && v.capture==Some(How::Shared);
        if !environment && v.shared_place(place)!=Some(place) {return None}
        let n=self.graph.point(at);
        let history=self.reaching.get(&self.graph,at);
        let mut names=BTreeSet::new();
        let mut possible=None;
        for k in &self.relations.kept[n] {
            let b=&self.borrows[k.loan];
            let holder=&self.vars[k.by];
            if b.shared_lender(&self.vars)!=Some(place) || !binder(holder) || k.by==place || !self.live(k.by,n) {continue}
            if !history.contents(&holder.key).any(|r|r.loan==b.id && r.current && r.invalidated.is_none()) {continue}
            if history.required(&holder.key,place) {
                names.insert(k.by);
            } else if !environment && names.is_empty() && possible.is_none() {
                possible=self.shared_choice(at,k.by,place).map(|choice|SharedAccess::Possible{by:k.by,choice});
            }
        }
        if environment {return Some(SharedAccess::Environment(names.into_iter().collect()))}
        rustviz_words::NonEmpty::collect(names).map(SharedAccess::LentTo).or(possible)
    }

    pub fn movement(&self, place:Slot, at:At, lost:&[Taken], row:impl Fn(&Taken)->usize) -> Option<Movement> {
        if lost.is_empty() {return None}
        let contains=|a:Slot,b:Slot|self.vars[a].key.contains(&self.vars[b].key);
        let partial=lost.iter().all(|m|!contains(m.place,place));
        let mut by_lines=BTreeMap::<_,Vec<_>>::new();
        if !partial {
            // A move of an owner also takes this place. Test the flag
            // for this place even if one way takes it directly.
            by_lines.insert(lost.iter().map(&row).collect(),vec![place]);
            let possible=self.flow.can_skip_move(&self.graph,place,at);
            return Some(Movement {possible,partial,by_lines})
        }

        let parts=lost.iter().map(|m|m.place).collect::<BTreeSet<_>>();
        let certain=parts.iter().copied().filter(|&s| {
            if self.flow.can_skip_move(&self.graph,s,at) {return false}
            // A move of an enum changes the flags of every variant.
            // It cannot prove which payload was present.
            let key=&self.vars[s].key;
            !lost.iter().any(|m| {
                let owner=&self.vars[m.place].key;
                owner.contains(key) && key.projection[owner.projection.len()..]
                    .iter().any(|p|matches!(p,Part::Downcast(_)))
            })
        }).collect::<Vec<_>>();
        let possible=certain.is_empty();
        if possible {
            let operands=lost.iter().map(|m|m.operand).collect::<BTreeSet<_>>();
            by_lines.insert(lost.iter().map(&row).collect(),operands.into_iter().collect());
        } else if certain.len()==parts.len() {
            // Rustc may split one written operand into several paths.
            let mut rows=BTreeMap::<_,BTreeSet<_>>::new();
            for m in lost {rows.entry(m.operand).or_default().insert(row(m));}
            for (s,lines) in rows {by_lines.entry(lines).or_default().push(s);}
        } else {
            // A certain loss explains the restriction on every way.
            // Include a move of its parent, but no moves of siblings.
            for s in certain {
                let rows=lost.iter().filter(|m|contains(m.place,s)).map(&row).collect();
                by_lines.entry(rows).or_default().push(s);
            }
        }
        Some(Movement {possible,partial,by_lines})
    }

    /// The name denotes the guard's shared pointer throughout the
    /// test. Its last actual read can come earlier. Keep the store
    /// that reached this way, including the right or-pattern input.
    pub fn active_guard(&self,place:Slot,at:At)->Option<usize> {
        let &alias=self.limits.guards.get(&place)?;
        if !self.flow.certainty(&self.graph,alias,at).whole() {return None}
        let n=self.graph.point(at);
        self.reaching.get(&self.graph,at).contents(&self.vars[alias].key).find_map(|r| {
            let b=&self.borrows[r.loan];
            if !r.definition || b.into!=alias {return None}
            (self.flow.loans(at).iter().any(|l|l.id==b.id) ||
                self.source.in_guard(self.graph.id(b.made)?,n)).then_some(b.id)
        })
    }

    pub fn has_storage(&self,place:Slot,at:At)->bool {
        self.flow.certainty(&self.graph,place,at).stored || self.active_guard(place,at).is_some()
    }

    pub fn state(&self, place: Slot, at: At) -> State {
        crate::checker::budget::Work::State.charge(1);
        let v = &self.vars[place];
        let value = self.flow.certainty(&self.graph, place, at);
        let history = self.reaching.get(&self.graph,at);
        let lost = if value.absent || value.partial {
            self.flow.moves(&self.graph,&self.vars,place,at).collect()
        } else { vec![] };
        let limits = self.limits(place, at).collect::<Vec<_>>();
        let mut carries = BTreeSet::new();
        let mut former = BTreeSet::new();
        let mut blocked = BTreeSet::new();
        for r in history.contents(&v.key) {
            carries.insert(r.loan);
            if !r.current {former.insert(r.loan);}
            if let Some(point) = r.invalidated { blocked.insert((r.loan,point)); }
        }
        if v.key.projection.is_empty() {
            blocked.extend(history.region_blocked(v.key.local));
        }
        // A reference stored inside a collection can come from outside
        // the local BorrowSet. Only a conflict or an invalidation of that
        // origin can prevent a read, not the absence of a local loan ID.
        let guard=self.active_guard(place,at);
        let readable = (value.whole() || guard.is_some()) && blocked.is_empty() && limits.iter().all(|r| r.mode != Mode::Exclusive);
        let shared=self.shared_access(place,at);
        let unrestricted=guard.is_none() && limits.is_empty() && shared.is_none();
        let writable = readable && v.writable && unrestricted;
        let movable = readable && (v.ty.copy || v.can_move_out && unrestricted);
        let previous = v.parent.is_none_or(|s| {
            let base = self.flow.certainty(&self.graph,s,at);
            base.present && !base.absent
        });
        let assignable = guard.is_none() && value.stored && previous && shared.is_none() && (v.writable || !value.ever && v.parent.is_none()) &&
            limits.iter().all(|l| self.vars[self.borrows[l.loan].place].key.projection.iter().skip(v.key.projection.len())
                .any(|p| *p == Part::Deref));
        State { value, guard, lost, limits, shared, former, carries: carries.into_iter().collect(), blocked: blocked.into_iter().collect(),
            target: self.referent(place,at), writable, readable, movable, assignable }
    }
}
