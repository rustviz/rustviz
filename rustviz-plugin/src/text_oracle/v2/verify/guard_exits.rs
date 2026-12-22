//! The two StorageDead instructions for a guarded reference binding
//! can carry the same closing-brace span. Distinguish the failed guard
//! from completion of the arm by following the real switch targets.
use super::*;
use rustc_hir as hir;

#[derive(Clone, Serialize)]
pub(in super::super) struct GuardExits {
    pub(in super::super) line: usize,
    #[serde(serialize_with = "location")]
    pub(super) view: Location,
    #[serde(serialize_with = "location")]
    pub(super) first: Location,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) second: Option<String>,
    #[serde(serialize_with = "location")]
    pub(super) success: Location,
    #[serde(serialize_with = "location")]
    pub(super) failure: Location,
    pub(super) mutable: bool,
    #[serde(serialize_with = "locations")]
    pub(super) tests: Vec<Location>,
    pub(super) paths: Vec<[String; 2]>,
    pub(super) targets: Vec<[String; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(in super::super) rhs_if: Option<bool>,
    // None denotes a limit on a failing edge, before the scope ends.
    pub(in super::super) passed: Option<bool>,
    pub(in super::super) continuing: Option<Named>,
}

impl Compiler<'_, '_> {
    // After one selected decision, the next decision or the end
    // must follow without any further branch. Allow merged entries.
    pub(super) fn guard_retirement(&self, start: Location, ends: &BTreeSet<Location>) -> Option<Location> {
        let mut at = start;
        for _ in 0..=self.next.len() {
            if ends.contains(&at) {
                return Some(at);
            }
            let next = self
                .next
                .get(&at)?
                .iter()
                .copied()
                .find(|&next| self.real_edge(at, next))?;
            if !self.normal_step(at, next) {
                return None;
            }
            at = next;
        }
        None
    }

    pub(super) fn guard_switch(&self, expr: &hir::Expr<'_>) -> Option<(Location, [Location; 2])> {
        if expr.span.is_dummy() || expr.span.from_expansion() {
            return None;
        }
        let mut switches = self
            .mir
            .basic_blocks
            .iter_enumerated()
            .filter_map(|(bb, block)| {
                let at = self.mir.terminator_loc(bb);
                let TerminatorKind::SwitchInt { discr, targets } = self.term(at)? else {
                    return None;
                };
                if block.is_cleanup
                    || !expr.span.source_equal(self.mir.source_info(at).span)
                    || !discr.ty(self.mir, self.tcx).is_bool()
                {
                    return None;
                }
                let edges = [0, 1].map(|v| targets.target_for_value(v).start_location());
                (edges[0] != edges[1] && edges.iter().all(|&to| self.real_edge(at, to)))
                    .then_some((at, edges))
            });
        let test = switches.next()?;
        switches.next().is_none().then_some(test)
    }

    pub(super) fn guard_input(&self, name: &Named) -> bool {
        let l = name.id.local;
        let mut info = self
            .mir
            .var_debug_info
            .iter()
            .filter(|d| d.name.as_str() == name.name);
        l.index() > 0
            && l.index() <= self.mir.arg_count
            && self.mir.local_decls[l].ty.is_bool()
            && name.id.projection.is_empty()
            && info.next().is_some_and(
                |d| matches!(d.value, VarDebugInfoContents::Place(q) if q.as_local() == Some(l)),
            )
            && info.next().is_none()
    }

    pub(super) fn guarded_scope_ends(&self, out: &mut [Proven], extra: &marks::Extra<'_>) {
        let rows = extra.rows;
        let mut edits = Vec::new();
        for p in out.iter() {
            let Some((name, pair)) = self.guard_pair(p, rows) else {
                continue;
            };
            if let Some(tested)=&pair.continuing {
                let mut early=out.iter().filter(|q| {
                    matches!(q.fact(),Fact::StorageEnd{place,initialized:Some(true),parameter:false} if *place==name)
                        && matches!(q.execution.early_exits.as_slice(),[(_,false,_)])
                        && matches!(q.cue(),Some(Cue::ExitBranch{condition,chain:None,..})
                            if matches!(condition.as_ref(),Cue::Boolean{tested:t,value:true} if t==tested))
                });
                if early.next().is_none() || early.next().is_some() {continue}
            }
            let indices = |at| {
                let mut candidates = out.iter().enumerate().filter_map(|(i, q)| {
                    (q.domain.witness == MarkWitness::Point(Cut::At(at))
                        && q.execution.phrase.is_none() && q.execution.early_exits.is_empty()
                        && matches!(q.fact(), Fact::StorageEnd { initialized: Some(true), place, parameter: false }
                            if *place == name)).then_some(i)
                });
                let id = candidates.next()?;
                candidates.next().is_none().then_some(id)
            };
            let (Some(i), Some(j)) = (indices(pair.success), indices(pair.failure)) else {
                continue;
            };
            if pair.second.is_none() {
                // These two StorageDead statements share one dot. Their
                // distinct arm choices must select the exact retirement
                // edges of the Boolean guard, not just the same row.
                let valid = |q: &Proven, pass: bool| {
                    let Some((split, to)) = q.arm else {return false};
                    let Some(Cue::All(parts)) = q.cue() else {return false};
                    let [(_,_,Cue::Enum{choice:Choice::Variant(_),..}),
                         (_,_,Cue::Boolean{tested,value})] = parts.as_slice() else {return false};
                    split==pair.first && self.guard_input(tested)
                        && pair.targets[0][usize::from(*value)]==format!("{to:?}")
                        && pair.paths[0][usize::from(*value)]==if pass {"pass"} else {"fail"}
                };
                // Reservations for two StorageDead sites are distinct
                // until layout. Replay checks the final shared node.
                let line=|n| extra.source_line(n, p.domain.body.def_index());
                if out[i].node != out[j].node
                    && !(line(out[i].node).is_some() && line(out[i].node)==line(out[j].node))
                    || !valid(&out[i],true) || !valid(&out[j],false) {
                    continue;
                }
            }
            edits.push((
                i,
                GuardExits {
                    passed: Some(true),
                    ..pair.clone()
                },
            ));
            edits.push((
                j,
                GuardExits {
                    passed: Some(false),
                    ..pair.clone()
                },
            ));
            for (k, q) in out.iter().enumerate() {
                let MarkWitness::Edge(from, to) = q.domain.witness else {
                    continue;
                };
                if q.arm != Some((from, to)) || q.contrast.is_some() {
                    continue;
                }
                let belongs = match q.fact() {
                    Fact::DirectLimit{holder,limit:ReferenceLimitKind::Branch,..}=>*holder==name,
                    Fact::End{loan,link:None,possible:None,returning:None,purpose:None,
                        guard_end:None,secondary:None,..}=>loan.receiver.as_ref()==Some(&name),
                    _=>false,
                };
                let Some(Cue::All(terms)) = q.cue() else {continue};
                let [(_,_,Cue::Enum{choice:Choice::Variant(_),..}),rest @ ..]=terms.as_slice()
                    else {continue};
                if !belongs || !(2..=3).contains(&rest.len()) || rest.len()>pair.tests.len()
                    || rest.last().is_none_or(|(a,b,_)| *a!=format!("{from:?}") || *b!=format!("{to:?}")) {
                    continue;
                }
                // Each named operand selects the actual next test. An
                // earlier shortcut into the final test cannot be hidden
                // behind a cue for only one incoming path.
                let mut used=BTreeSet::new();
                if rest.iter().enumerate().all(|(i,(split,leg,cue))| {
                    let Cue::Boolean{tested,value}=cue else {return false};
                    let next=rest.get(i+1).map_or("fail",|(at,_,_)|at.as_str());
                    let edge=usize::from(*value);
                    *split==format!("{:?}",pair.tests[i])
                        && self.guard_input(tested) && used.insert(&tested.name)
                        && pair.targets[i][edge]==*leg && pair.paths[i][edge]==next
                        && (i==0 || pair.paths[..i].iter().flatten().filter(|p|*p==split).count()==1)
                }) {
                    edits.push((k,pair.clone()));
                }
            }
        }
        for (i, pair) in edits {
            let edge=pair.passed.is_none();
            out[i].execution.guard_exits = Some(Box::new(pair));
            if edge {
                let (long,short)=templates::render(&out[i]);
                if long.split_whitespace().count()>25 || short.split_whitespace().count()>25 {
                    out[i].execution.guard_exits=None;
                }
            }
        }
    }
}
