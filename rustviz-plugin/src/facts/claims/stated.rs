//! Stated claims. Producers register typed requests, never answers. Resolve
//! homes and run monitors only for clauses which survive the final layout.
use super::super::draw_model::{self};
use super::*;
use access::{Accesses};
use rustc_middle::mir;
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Template {
    Loan(usize, fam1::P),
    LastUse,
    SomeLastUse,
    OneLastUse,
    Moved(TransferId),
    Flow(usize),
    Unusable,
    Owns,
    ScopeEnd,
    Init(Option<Location>),
}

#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub template: Template,
    pub marks: Vec<MarkRef>,
    pub leg: Leg,
    pub slot: String,
}
// These observations use the independent checker directly. Keep a
// separate index so they neither renumber solver requests nor spend
// their budget. Resolve strokes after the runtime graph is frozen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Binding {
    Declaration,
    Argument,
    Install(Location, Vec<usize>),
    Format(Location),
    Consume(Location),
    Fork(draw_model::BranchId, Vec<usize>),
    Drop(Location, Vec<usize>),
    Scope(Location, Vec<usize>),
    Join(Location, Vec<usize>),
    Bracket(MarkRef),
    Last(Location, Option<Location>),
    Holds {
        mark: Option<MarkRef>,
        segment: Option<(SiteId, SiteId, Leg)>,
        fields: Vec<usize>,
        lent: Option<Location>,
    },
}

pub(crate) struct Registry {
    access: Accesses,
    pub(super) transfers: std::rc::Rc<fam2::Operands>,
    pub(super) flows: RefCell<Vec<fam2::P>>,
    requests: RefCell<Vec<Request>>,
    bindings: RefCell<Vec<(Binding, Local, String)>>,
}
impl Registry {
    pub(crate) fn new<'tcx>(transfers: std::rc::Rc<fam2::Operands>, body: &mir::Body<'tcx>) -> Option<Self> {
        Some(Self {
            transfers,
            flows: Default::default(),
            access: access::accesses(body),
            requests: Default::default(),
            bindings: Default::default(),
        })
    }
    pub(crate) fn is_call(&self, arrow: &draw_model::ArrowRecord) -> bool {
        arrow.at.is_some_and(|at| self.access[&at].call)
    }
    pub(crate) fn record(&self, model: &BodyModel, q: Request) -> String {
        let mut requests = self.requests.borrow_mut();
        let id = ClaimId(model.body_id.clone(), requests.len() as u32);
        requests.push(q);
        format!("@{}:{}", id.0.def_index(), id.1)
    }
    pub(crate) fn binding(&self, model: &BodyModel, kind: Binding, local: Local, slot: &str) -> String {
        let mut requests = self.bindings.borrow_mut();
        let i = requests.len();
        requests.push((kind, local, slot.to_owned()));
        format!("@binding:{}:{i}", model.body_id.def_index())
    }
}

// Independent hooks, including the transfer combiner. None means this
// family cannot yet certify a subject. Keep its wording and unknowns.

