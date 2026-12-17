//! Relate a proved MIR observation to the visible source interval.
//! A binding can have a value in MIR well before the source let ends.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
};
use rustc_span::Span;

#[derive(Default)]
struct Extents {
    bindings: Vec<(Span, Span)>,
    labelled: Vec<Span>,
    blocks: Vec<Span>,
    assigns: Vec<(Span, Span)>,
}
impl<'tcx> Visitor<'tcx> for Extents {
    fn visit_stmt(&mut self, s: &'tcx hir::Stmt<'tcx>) {
        if let hir::StmtKind::Let(l) = s.kind {
            if !s.span.from_expansion() {
                self.bindings.push((l.pat.span, s.span));
            }
        }
        intravisit::walk_stmt(self, s)
    }
    fn visit_block(&mut self, b: &'tcx hir::Block<'tcx>) {
        if !b.span.from_expansion() {
            self.blocks.push(b.span);
        }
        intravisit::walk_block(self, b)
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if matches!(
            e.kind,
            hir::ExprKind::Block(_, Some(_)) | hir::ExprKind::Loop(..)
        ) {
            self.labelled.push(e.span.source_callsite());
        }
        if let hir::ExprKind::Assign(lhs, _, _) = e.kind {
            self.assigns
                .push((lhs.span.source_callsite(), e.span.source_callsite()));
        }
        intravisit::walk_expr(self, e)
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn source_intervals(
        &self,
        facts: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
        rows: &marks::Rows,
    ) {
        let Some(id) = self.mir.source.def_id().as_local() else {
            return;
        };
        let mut extents = Extents::default();
        extents.visit_body(self.tcx.hir_body_owned_by(id));
        let row = |s: Span| rows.get(&self.tcx.row_of(s).0).map(|x| x.0);
        let last = |s: Span| rows.get(&self.tcx.end_row_of(s).0).map(|x| x.0);
        let mut pending = BTreeMap::new();
        for (l, d) in self.mir.local_decls.iter_enumerated() {
            if !d.is_user_variable() || d.source_info.span.from_expansion() {
                continue;
            }
            if let Some((_, s)) = extents
                .bindings
                .iter()
                .find(|(pat, _)| pat.contains(d.source_info.span))
            {
                let (Some(lo), Some(hi)) = (row(*s), last(*s)) else {
                    continue;
                };
                if lo < hi {
                    pending.insert(l, (lo, hi));
                }
            }
        }
        facts.retain_mut(|p| {
            let Some(node) = nodes.get(p.node) else {
                return true;
            };
            let Some(line) = node
                .attribute("data-rv-line")
                .and_then(|x| x.parse::<usize>().ok())
            else {
                return true;
            };
            match &mut p.fact {
                Fact::Access {
                    place, access, gap, ..
                } => {
                    // The environment borrow is in the enclosing MIR.
                    // Inside the closure the same spelling names the
                    // capture. Only its own aggregate can justify this.
                    if let Some((k, _)) = p.execution.capture_loan {
                        let (&at, _) = self.bwf.borrow_set.location_map().get_index(k).unwrap();
                        let span = self.mir.source_info(at).span.source_callsite();
                        if matches!((row(span), last(span)), (Some(a),Some(b)) if a <= line && line < b) {
                            p.evidence.push_str(&format!("; closure capture bw{k} at {at:?}, inside environment source span"));
                        } else {
                            p.execution.capture_loan = None;
                        }
                    }
                    // A point on a switch is before either arm. The next
                    // source gap can be inside an arm that ends the borrow.
                    if let (Access::Constraint{guarded:false,..},MarkWitness::Point(Cut::Before(at))) =
                        (&*access,&p.domain.witness) {
                        let block = &self.mir[at.block];
                        p.execution.test_borrow=at.statement_index==block.statements.len()
                            && matches!(block.terminator().kind,TerminatorKind::SwitchInt{..})
                            && row(self.mir.source_info(*at).span.source_callsite())==Some(line);
                    }
                    let Some(&(lo, hi)) = pending.get(&place.id.local) else {
                        return true;
                    };
                    if matches!(
                        access,
                        Access::Initialized
                            | Access::Read
                            | Access::ReferenceSlot
                            | Access::SharedDuring
                    ) && lo <= line
                        && line < hi
                    {
                        *gap = None;
                        *access = Access::BeforeBinding {
                            first: lo,
                            last: hi,
                        };
                        p.evidence.push_str(&format!(
                            "; HIR let L{lo}–{hi}, name unavailable at L{line}"
                        ));
                    }
                }
                Fact::Join { place, .. } => {
                    let MarkWitness::Point(Cut::Before(at)) = p.domain.witness else {
                        return false;
                    };
                    // The dot may also be an end-of-scope marker.
                    // Even a real earlier merge does not describe a name
                    // in the gap beyond the closing brace of its block.
                    let decl = self.mir.local_decls[place.id.local].source_info.span;
                    if let Some((_, binding)) =
                        extents.bindings.iter().find(|(pat, _)| pat.contains(decl))
                    {
                        if extents.blocks.iter().any(|&b| {
                            b.contains(*binding) && last(b).is_some_and(|end| end <= line)
                        }) {
                            return false;
                        }
                    }
                    // The target of an early break is shared with the tail.
                    // Both paths arrive at the *end* of the expression. Its
                    // binding span or the whole expression can own the Goto.
                    let site = self.mir.source_info(at).span.source_callsite();
                    if extents.labelled.iter().any(|&s| {
                        let (Some(lo), Some(hi)) = (row(s), last(s)) else {
                            return false;
                        };
                        lo <= line
                            && line < hi
                            && (row(site).is_some_and(|r| r <= lo || r == hi)
                                || self.prev[&at].iter().any(|&pred| {
                                    self.mir.source_info(pred).span.source_callsite() == s
                                }))
                    }) {
                        return false;
                    }
                    // A replacement is not a permission at the source gap.
                    // Follow the unique normal path, including Drop::target,
                    // to the first write covering this place. A write in a
                    // single predecessor cannot satisfy this test.
                    let mut z = at;
                    for _ in 0..self.next.len() {
                        if let Some((dest, _)) = self.assignment(z) {
                            if dest.local == place.id.local {
                                let span = self.mir.source_info(z).span.source_callsite();
                                p.execution.join_store = PlaceId::new(self.tcx, *dest)
                                    .contains(&place.id)
                                    && extents.assigns.iter().any(|&(lhs, whole)| {
                                        lhs.contains(span) && last(whole) == Some(line)
                                    });
                                break;
                            }
                        }
                        let Some(&next) = self.next.get(&z).and_then(|ns| {
                            ns.iter()
                                .find(|&&b| self.real_edge(z, b) && !self.mir[b.block].is_cleanup)
                        }) else {
                            break;
                        };
                        if !self.normal_step(z, next)
                            || next == at
                            || self.prev[&next]
                                .iter()
                                .any(|&x| x != z && self.real_edge(x, next))
                        {
                            break;
                        }
                        z = next;
                    }
                }
                _ => (),
            }
            true
        })
    }
}
