//! Rustc's answers, indexed by MIR point and incoming or outgoing edge.
//! Nothing here depends on the layout, generated SVG or words of a tooltip.

mod rows;
pub(crate) mod file;
pub(crate) use rows::RowOf;
pub(crate) mod columns;
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::mir::{self, Body, Local, Location, Place};
use rustc_middle::ty::{self, Ty, TyCtxt};
use rustc_span::Span;
use rustviz_words::{How, Name, Part};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub(crate) mod budget;
mod mutability;
pub(crate) mod session;
pub(crate) mod inventory;
// Second extraction for the independent completeness checks only.
// The product reads no records from this module.
pub(crate) mod inspect;
pub(crate) use rustviz_page::plan::{At,GapId,Input,Point,Slot,Way};
mod graph;
pub(crate) use graph::*;
mod places;
pub(crate) use places::*;
mod calls;
pub(crate) mod names;
mod tokens;
mod events;
pub(crate) use events::*;
mod dataflow;
pub(crate) use dataflow::*;
mod destruction;
pub(crate) use destruction::*;
mod routes;
pub(crate) use routes::*;
mod temporaries;
pub(crate) use temporaries::*;
mod history;
pub(crate) use history::*;
mod intervals;
pub(crate) use intervals::{Interval,Tenure};
mod expansions;
mod limits;
pub(crate) use limits::*;
mod signature;
pub(crate) use signature::*;
mod source;
pub(crate) use source::*;
mod origins;
mod loans;
pub(crate) use loans::*;

/// All identities and queries of a single borrow-checked body. The result
/// owns no rustc context or MIR. Locations and local numbers are just keys.
pub(crate) struct Table {
    pub environment:rustviz_words::Environment,
    pub def: DefId,
    pub name: String,
    pub source: BodySource,
    panel: rustviz_words::Panel,
    pub expansions: expansions::Expansions,
    pub signature: Vec<Tie>,
    pub graph: Graph,
    pub vars: Vec<Variable>,
    pub steps: Vec<Step>,
    pub detached: Vec<Detached>,
    pub saved: Vec<Saved>,
    pub borrows: Vec<Borrow>,
    pub flow: Flow,
    pub routes: Routes,
    pub temporaries: Temporaries,
    pub limits: Limits,
    pub reaching: Reaching,
    pub relations: Relations,
    pub cleanup: Vec<Cleanup>,
    pub field_ends:Vec<FieldEnd>,
    pub destruction: BTreeMap<Point, Destruction>,
}

pub(crate) fn read(tcx: TyCtxt<'_>, def: LocalDefId) -> Table {
    read_named(tcx,def,&Default::default(),&Default::default())
}

impl Table {
    /// Repeated tests of a pattern can give one written operation
    /// several MIR locations. Compare its span including hygiene.
    pub fn same_origin(&self,a:Point,b:Point)->bool {
        let span=self.graph.nodes[a].span;
        !span.is_dummy() && span==self.graph.nodes[b].span
    }

    pub fn printed(&self, file:usize) -> Option<rustviz_words::Row> {
        self.panel.row(std::num::NonZeroUsize::new(file)?)
    }
}

#[derive(Default)]
pub(crate) struct Sources<'tcx> {
    names:names::BindingNameCache,
    writes:events::Writes<'tcx>,
}

impl Sources<'_> {
    pub fn for_file(file:&file::Source)->Self {
        let mut sources=Self::default();
        sources.names.skip_rows.extend(file.skip_rows());
        sources
    }
    pub fn skips_item(&self,tcx:TyCtxt<'_>,def:LocalDefId,row:usize)->bool {
        self.names.skip_rows.contains(&row) &&
            !self.names.body_binding_names(&tcx,def).marked_lets.contains(&row)
    }
}

pub(crate) fn read_named<'tcx>(tcx:TyCtxt<'tcx>,def:LocalDefId,sources:&Sources<'tcx>,
                              panel:&rustviz_words::Panel)->Table {
    let names=&sources.names;
    let raw = crate::checker::session::facts(tcx, def);
    let b = &raw.body;
    let graph = Graph::new(tcx, b);
    let mut surface=source::surface(tcx,def);
    let mut p=Places::new(tcx,b,&mut surface,sources);
    let (steps, borrows, detached) = events::read(tcx, raw, &graph, &mut p, &surface.calls,&sources.writes);
    let moves = rustc_mir_dataflow::move_paths::MoveData::gather_moves(b, tcx, |_| true);
    let path_slots: Vec<_> = moves.move_paths.iter().map(|path| p.intern(path.place)).collect();
    let (destruction, saved) = destruction::read(tcx, b, &graph, &mut p);
    let fields=p.drop_fields(moves.moves.iter().map(|m|path_slots[m.path.index()]));
    let source = source::read(surface,def,b,&graph,&mut p.vars,&steps,names);
    let flow = dataflow::analyze(tcx, raw, &graph, &p, &borrows, &moves,&path_slots,&source,&steps,&detached);
    let relations = loans::analyze(raw, &graph, &p, &steps, &borrows, &flow);
    let temporaries = temporaries::analyze(&graph,&p.vars,&source,&destruction,&borrows,&flow,&relations);
    p.number_temporaries(&temporaries);
    let routes = routes::analyze(&graph,&source.ops,&flow,&p.vars,&steps,&borrows,&destruction,&temporaries,&source.write_targets);
    let reaching = history::analyze(&graph, &p.vars, &steps, &borrows, &flow, &relations,&source.ops);
    let limits = limits::analyze(&graph, &p.vars, &steps, &borrows, &flow, &relations, &destruction,&routes,&temporaries,&source);
    let signature = signature::read(tcx,def.to_def_id());
    let mut table=Table { environment:events::environment(b.coroutine_kind()),panel:panel.clone(),cleanup:vec![],field_ends:vec![], expansions:Default::default(),routes, temporaries, source, signature, limits, saved, detached, reaching, def: def.to_def_id(), name: tcx.def_path_str(def), graph, vars: p.vars, steps, borrows, flow, relations, destruction };
    table.cleanup=destruction::occurrences(tcx,b,&p.raw,&table,&fields);
    table.field_ends=table.field_ends();
    table.expansions=expansions::analyze(&table);
    table
}

#[cfg(test)]
mod tests;
