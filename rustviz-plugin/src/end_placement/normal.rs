//! Map a compiler occurrence to the drawing's existing branch skeleton.
use super::{Path, Site};
use crate::expr_visitor::ExprVisitor;
use crate::facts::Ev;
use crate::svg_generator::data::{BranchType, ExternalEvent};
use rustc_middle::mir::Location;
use rustc_utils::BodyExt;
use std::collections::BTreeMap;

impl ExprVisitor<'_, '_> {
  /// A later operand in a let-chain is drawn on the success leg after it
  /// passes the earlier MIR switch, even when its own test ultimately fails.
  pub(super) fn normal_fork_site(
    &self,
    facts: &crate::facts::BodyFacts,
    switches: &BTreeMap<usize, Vec<Location>>,
    row: usize,
    e: &Ev,
    next: usize,
  ) -> (Site, bool) {
    let mut s = Site { row, path: Path::new(), before: None };
    let entry = self.locate(self.preprocessed_events, switches, e.display_location, e, next, &mut s);
    let body = &self.bwf.body;
    if !entry {
      // Bindings and later condition operands are drawn on the success
      // leg. Only use that layout once a real earlier switch was passed.
      let id = body.location_to_hir_id(e.display_location);
      for arm in crate::facts::enclosing_arms(self.tcx, id, true).into_iter().rev() {
        let Some((_, ExternalEvent::Branch { id, branch_type, .. })) =
          super::events_at(self.preprocessed_events, &s.path).and_then(|es| {
            es.iter().find(|(_, ev)| {
              matches!(ev, ExternalEvent::Branch { branches, .. }
                if branches.get(arm.index).is_some_and(|b| b.source == Some(arm)))
            })
          })
        else {
          continue;
        };
        let passed = facts.switches.iter().any(|x| {
          x.branch == Some(arm.branch)
            && super::dominates(body, x.edge.switch, e.location)
            && x.edge.switch != e.location
        });
        if passed && !matches!(branch_type, BranchType::Loop(..)) {
          s.path.push((*id, arm.index));
          s.before = None;
        }
      }
    }
    (s, entry)
  }

}
