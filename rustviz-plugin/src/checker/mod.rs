//! Rustc's answers, indexed by MIR point and incoming or outgoing edge.
//! Nothing here depends on the layout, generated SVG or words of a tooltip.

use crate::row_space::RowOf;
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::mir::{self, Body, Local, Location, Place};
use rustc_middle::ty::{self, Ty, TyCtxt};
use rustc_span::Span;
use rustviz_words::{How, Name, Part};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

mod graph;
pub(crate) use graph::*;
mod places;
pub(crate) use places::*;
