//! Serialize both styles, then parse the final SVG again. Identity includes
//! geometry and site/occurrence tokens, not just a possibly shared rv-id.
use super::replay::*;
use super::*;
use roxmltree::Document;
use std::fmt::Write;
#[derive(Default)]
pub(super) struct Audit {
    pub records: Vec<Value>,
    pub internal: Vec<Value>,
    pub field_writes: Vec<Value>,
    pub cleanup: Vec<(usize, verify::Proven)>,
    pub gaps: Vec<Value>,
    pub unproved: Vec<Value>,
    pub errors: Vec<String>,
    pub printed: Vec<verify::Proven>,
}

#[derive(Default)]
struct Print {
    explain: String,
    brief: String,
    ids: String,
    before_dot: Option<String>,
}

// The failure branch of a standard assertion calls the generated
// reporter. Its boundary may be a real, non-cleanup MIR edge. Keep
// that proof separate from the end a student sees on success.
fn assertion_exit(path: &Cue) -> bool {
    match path {
        Cue::AssertFailure { .. } => true,
        Cue::All(conditions) => conditions.iter().any(|(_, _, c)| assertion_exit(c)),
        Cue::WrittenArm { path, .. } => assertion_exit(path),
        Cue::ForPass { condition: Some(test), .. } | Cue::LoopPass { condition: test, .. } =>
            assertion_exit(test),
        _ => false,
    }
}

impl Print {
    fn append(&mut self, proof: &verify::Proven, id: usize, under_arm:bool) -> ([usize; 2], [usize; 2]) {
        let (e, b) = templates::sentence(proof,under_arm);
        if self.ids.is_empty() {
            self.before_dot.clone_from(&proof.execution.before_dot);
        }
        if !self.ids.is_empty() {
            self.ids.push(' ');
            self.explain.push(' ');
            self.brief.push(' ');
        }
        let (a, c) = (self.explain.len(), self.brief.len());
        self.explain.push_str(&e);
        self.brief.push_str(&b);
        write!(
            self.ids,
            "{id}:{a}-{}:{c}-{}",
            self.explain.len(),
            self.brief.len()
        )
        .unwrap();
        ([a, self.explain.len()], [c, self.brief.len()])
    }
    fn attrs(&self) -> String {
        if self.ids.is_empty() {
            return String::new();
        }
        let mut attrs = format!(
            r#"{TEXT}="{}" {BRIEF}="{}" {IDS}="{}""#,
            escape(&escape(&self.explain)),
            escape(&escape(&self.brief)),
            self.ids
        );
        if let Some(id) = &self.before_dot {
            write!(attrs, r#" {BEFORE}="{id}""#).unwrap();
        }
        attrs
    }
}

// An end on an early return or jump can share a mark with an
// earlier operation. Even a proven common heading on the first
// sentence can then sound unconditional on the scope-end sentence.
// Keep the exit's own qualifier in each style. An iterator item alone
// describes a pass, not a conditional departure within that pass.
pub(super) fn separate_receipt(head: &verify::Proven, p: &verify::Proven) -> bool {
    // A payload can be prepared on just one edge of an assignment.
    // Even when both proofs use the same edge, the next sentence
    // must not imply that another arm also acquired the payload.
    matches!(head.fact(), Fact::Store { .. })
        && (head.execution.pending_let.is_some()
            || matches!(head.fact(), Fact::Store { origin: Some(StoreOrigin::Aggregate { .. }), .. }))
        && matches!(p.fact(), Fact::Store { .. } | Fact::Handoff { .. })
        && p.fact().receipt().is_some()
        && templates::prefix(p).is_some_and(|s| s != "On each pass, ")
}

pub(super) fn separate_clause(head: &verify::Proven, p: &verify::Proven) -> bool {
    if separate_receipt(head, p) {
        return true;
    }
    // Give a complete receipt its own condition. A branch can
    // select the input even if both arms initialize the same name.
    // An end on the selecting edge also needs its own condition.
    // An earlier call can return on *both* outcomes of a later
    // test. Never turn that return into a success-only end.
    if head.execution.phrase.is_none()
        && p.execution.phrase.is_none()
        && !matches!(p.execution.pass_heading,Some(verify::PassHeading::Iterator{item:true,..}))
        && !matches!(p.cue(),Some(Cue::All(terms)) if
            matches!(terms.as_slice(),[(_,_,Cue::Enum{choice:Choice::Next(_),..}),
                (_,_,Cue::Enum{choice:Choice::Next(next),..})] if next=="Some"))
        && templates::prefix(p).is_some_and(|s| s != "On each pass, ")
        && (matches!(p.fact(), Fact::Store { .. } | Fact::Handoff { .. } | Fact::DirectLimit { .. })
            || matches!(p.fact(), Fact::End { .. } | Fact::CallerBoundary { .. })
                && matches!(p.domain().witness, MarkWitness::Edge(a,b) if p.arm()==Some((a,b)))
            || matches!(p.fact(), Fact::CallerBoundary { boundary: Boundary::Direct, .. })
                && matches!(head.fact(), Fact::End { .. })
                && matches!(head.domain().witness, MarkWitness::Edge(a,b) if p.arm()==Some((a,b))))
    {
        return true;
    }
    // Ending a guard loan does not itself move the payload. The
    // conditional move remains qualified beside the release, even
    // when an explicit test follows a successful question mark.
    if matches!(p.fact(), Fact::PartTaken { .. })
        && (matches!(p.cue(), Some(Cue::GuardCommit { .. }))
            || matches!(p.cue(), Some(Cue::All(parts)) if parts.iter().any(|(_, _, path)|
                matches!(path, Cue::Enum { choice: Choice::Continue, .. }))))
    {
        return true;
    }
    if !matches!(p.fact(), Fact::StorageEnd { .. } | Fact::NoPayload { .. }
        | Fact::Drop { scope_resource: Some(_), .. })
    {
        return false;
    }
    if p.execution.jump_origin.is_some() {
        return true;
    }
    if p.execution.return_operand.is_some() {
        return false;
    }
    let exits = &p.execution.early_exits;
    if exits.iter().any(|&(_, question, _)| question) || p.execution.bound_returns.is_some() {
        return true;
    }
    if matches!(p.cue(), Some(Cue::Enum { choice: Choice::Next(item), .. }) if item == "Some") {
        return false;
    }
    // The local may be wholly inside one arm, yet its caption can
    // carry an earlier, independent condition too. A successful ?
    // before a Ready match is one example. Repeat the whole chain.
    !exits.is_empty() || p.execution.arm_local_exit.is_none()
        || !matches!(p.cue(), Some(Cue::Enum { choice: Choice::Variant(_), .. }
            | Cue::Pattern { otherwise: false, .. }))
}

pub(super) fn emit<'tcx>(
    tcx: TyCtxt<'tcx>,
    xml: &str,
    panel: &str,
    bodies: &[SingleBody],
    facts: &CrateFacts,
    log: &mut Audit,
    rows: &marks::Rows,
    columns: &marks::Columns,
    tokens: &marks::FunctionTokens,
) -> Result<String, &'static str> {
    let first = log.records.len();
    let doc = Document::parse(xml).map_err(|_| "invalid layout XML")?;
    let nodes: Vec<_> = doc.descendants().filter(|n| n.is_element()).collect();
    let mut plans: BTreeMap<_, _> = bodies
        .iter()
        .filter_map(|b| {
            let id = b.function.body;
            let f = facts.bodies.iter().find(|f| f.def_id == id)?;
            Some((id.index.as_u32(), plan::Plan::new(b, f)))
        })
        .collect();
    let mut planned = BTreeSet::new();
    let mut painted = BTreeMap::new();
    let mut unanswered = BTreeMap::<_, Vec<_>>::new();
    for (i, n) in nodes.iter().enumerate() {
        if !n.has_attribute(TEXT) || !n.has_attribute("data-rv-id") {
            continue;
        }
        if let Some((outer, key)) = n
            .attribute("data-rv-v2-capture")
            .and_then(|s| s.split_once(':'))
        {
            if let (Ok(id), Ok(index), Some(local)) = (
                outer.parse::<u32>(),
                key.parse::<usize>(),
                n.attribute("data-rv-v2-local")
                    .and_then(|s| s.parse::<u32>().ok()),
            ) {
                if let Some(b) = bodies.iter().find(|b| b.function.body.index.as_u32() == id) {
                    if let Some(mark) = b.capture_marks.get(index) {
                        if let Some(plan) =
                            mark.closure.and_then(|c| plans.get_mut(&c.index.as_u32()))
                        {
                            if plan
                                .inline(i, b.function.body.expect_local(), local, &mark.occurrences)
                                .is_some()
                            {
                                planned.insert(i);
                            }
                        }
                    }
                }
            }
        }
        let body = [
            "data-rv-v2",
            "data-rv-v2-temp",
            "data-rv-v2-call",
            "data-rv-v2-return",
            "data-rv-site",
            "data-rv-from-site",
        ]
        .iter()
        .find_map(|a| n.attribute(*a)?.split_once(':')?.0.parse::<u32>().ok());
        if let Some(plan) = body.and_then(|b| plans.get_mut(&b)) {
            if n.attribute("data-rv-kind") == Some("dot") {
                painted.insert(i, plan.painted(*n));
            }
            let len = plan.requests.len();
            plan.tagged(i, *n);
            plan.ask(i,*n);
            if plan.requests.len() > len {
                planned.insert(i);
            }
        }
    }
    let mut proofs = vec![];
    let mut extra = marks::Extra::new(rows, nodes.len(), panel,tokens,columns);
    for body in &facts.bodies {
        for exit in &body.switches {
            if let (Some(branch), Some(arm)) = (exit.branch, exit.arm) {
                extra.entries.entry((body.def_id.index.as_u32(), branch.local_id.as_u32(), arm)).or_default()
                    .insert((exit.edge.switch, exit.edge.successor.start_location()));
            }
        }
    }
    if extra.timeline{
        for (index,n) in nodes.iter().enumerate(){
            if n.attribute("data-rv-kind")==Some("note") && n.has_attribute(TEXT) {
                if let (Some(ids),Some(line))=(n.attribute("data-rv-v2-static"),
                        n.attribute("data-rv-line").and_then(|x|x.parse().ok())) {
                    for token in ids.split_whitespace() {
                        if let Some((b,d))=token.split_once(':') {
                            if let (Ok(body),Ok(item))=(b.parse(),d.parse()) {
                                extra.static_notes.insert((body,item,line),index);
                            }
                        }
                    }
                }
            }
            if n.attribute("data-rv-kind")!=Some("dot"){continue}
            let Some((body,places))=n.attribute("data-hash").and_then(|x|x.parse().ok()).and_then(|h|columns.get(&h)) else{continue};
            if let Some(p) = plans.get(body) {
                p.scope_sites(index, *n, &mut extra);
            }
            if !n.attribute("data-rv-event").is_some_and(|e|e.split('+').any(|x|x.ends_with("go_out_of_scope"))){continue}
            let Some(line)=n.attribute("data-rv-line").and_then(|x|x.parse().ok()) else{continue};
            for p in places{
                extra.exits.insert((*body,p.clone(),line),index);
            }
        }
    }
    for mut p in plans.into_values() {
        p.producers(&mut extra);
        let answers = verify::prove(
            tcx,
            p.facts.def_id.expect_local(),
            &p.requests,
            &p.single,
            &p.results(),
            &p.unplaced(),
            &|proofs| p.required(proofs),
            &|i, v| p.accept(i, v),
            &mut extra,
            &nodes,
            &mut log.unproved,
        );
        if std::env::var_os("RV3_TOOLTIP_LOG").is_some() {
            let answered: BTreeSet<_> = answers.iter().map(|a| a.node()).collect();
            for r in &p.requests {
                if !answered.contains(&r.node) {
                    unanswered.entry(r.node).or_default().push(format!(
                        "{:?} {:?} {:?}",
                        r.question, r.domain.mark, r.domain.witness
                    ));
                }
            }
        }
        proofs.extend(answers);
    }
    if extra.timeline {
        let visible = bodies
            .iter()
            .map(|b| b.function.body.expect_local())
            .collect::<Vec<_>>();
        for f in &facts.bodies {
            let id = f.def_id.expect_local();
            if visible.contains(&id) {
                continue;
            }
            let Some(w) = plan::detached(f, &visible) else {
                continue;
            };
            // The inside of async code isn't drawn. Only what a finished
            // future does with an argument is said, where the caller makes it.
            let inside = crate::facts::in_async(tcx, id);
            proofs.extend(verify::prove(
                tcx,
                id,
                &[],
                &[],
                &BTreeSet::new(),
                &w,
                &|_| vec![],
                &|_, _| false,
                &mut extra,
                &nodes,
                &mut log.unproved,
            ).into_iter().filter(|p| !inside || matches!(p.fact(),
                Fact::Drop{decision:DropDecision::Inside{future:Some(_),..},..})));
        }
    }
    // Keep independently verified operand routes for testing C1.
    // An assertion's generated failure reporter never becomes a caption
    // or a credit for its successful comparison.
    proofs.retain(|p|{
        // A written message still borrows its inputs. Hide only the
        // generated report, boundaries and temporary destruction.
        let report = p.execution.report_input.is_some() || matches!(p.fact(),Fact::MacroInput{purpose:MacroUse::Failure,..}) ||
            (matches!(p.fact(),Fact::End{..}|Fact::CallerBoundary{..}|Fact::DirectLimit{..}
                |Fact::Drop{temporary:true,..})
                && p.cue().is_some_and(assertion_exit) && p.execution.message.is_none()) ||
            matches!(p.fact(),Fact::Handoff{delivery} if matches!(delivery.parcel,Some(Parcel::Assertion{failure:true,..})));
        if report && std::env::var_os("RV3_TOOLTIP_LOG").is_some(){
            log.internal.push(json!({"fact":p.fact(),"body":p.domain().body.def_index(),"cue":p.cue(),
                "route":p.route().iter().map(|l|format!("{l:?}")).collect::<Vec<_>>(),
                "witness":format!("{:?}",p.domain().witness)}));
        }
        !report
    });
    // A cleanup-only occurrence never grants an SVG contract credit.
    // Its proof stays separate from restrictions on a normal path
    // caused by a possible guard drop.
    let log_cleanup = std::env::var_os("RV3_TOOLTIP_LOG").is_some();
    proofs = proofs.into_iter().filter_map(|p| {
        if !p.execution.cleanup_only {
            return Some(p);
        }
        if log_cleanup {
            let id = log.internal.len();
            let (explain, brief) = templates::render(&p);
            log.internal.push(json!({"id":id,"rule":"C6","fact":p.fact(),"node":p.node(),"panel":panel,
                "body":p.domain().body.def_index(),"cue":p.cue(),"evidence":p.evidence(),
                "route":p.route().iter().map(|l|format!("{l:?}")).collect::<Vec<_>>(),
                "witness":format!("{:?}",p.domain().witness),"label":templates::prefix(&p),
                "explain":explain,"brief":brief}));
            log.cleanup.push((id,p));
        }
        None
    }).collect();
    // An arrow takes priority for a transfer. The source dot can
    // still state a separately proved change, e.g. loss of access.
    // A whole and projected dot may carry the same exact end.
    // Choose the most precise proved column before claiming the key.
    let exact = |p: &verify::Proven| {
        let id = match p.fact() {
            Fact::End { loan, .. } | Fact::Borrow { loan, .. } | Fact::Reserve { loan, .. } => {
                &loan.source.id
            }
            Fact::Drop { place, .. } => &place.id,
            _ => return false,
        };
        painted.get(&p.node()).is_some_and(|ps| ps.contains(id))
    };
    let mut precise = BTreeSet::new();
    for p in &proofs {
        if matches!(p.fact(), Fact::End { .. } | Fact::Drop { .. }) && exact(p) {
            precise.insert(p.key());
        }
    }
    proofs.retain(|p| {
        !matches!(p.fact(), Fact::End { .. } | Fact::Drop { .. })
            || exact(p)
            || !precise.contains(&p.key())
    });
    // Prioritize the *mark*, never an individual record ahead of
    // other changes at the same point (including a last read).
    // The incoming read already carries the approach through a guard.
    // Its AfterNormal consequence is the same operation and place.
    let exact_moves:BTreeSet<_>=proofs.iter().filter(|p|
        matches!(p.fact(),Fact::PartTaken{..}) &&
        matches!(p.domain().witness,MarkWitness::Point(Cut::At(_))))
        .map(|p|(p.node(),p.key())).collect();
    proofs.retain(|p|!matches!(p.fact(),Fact::PartTaken{..}) ||
        !matches!(p.domain().witness,MarkWitness::Point(Cut::AfterNormal(_))) ||
        !exact_moves.contains(&(p.node(),p.key())));
    let loop_marks: BTreeSet<_> = proofs
        .iter()
        .filter(|p| {
            matches!(
                p.fact(),
                Fact::Borrow {
                    usage: Some(BorrowUse::Loop { .. }),
                    ..
                }
            )
        })
        .map(|p| p.node())
        .collect();
    proofs.sort_by_key(|p| {
        (
            p.capture().is_some(),
            // State ownership at future creation before discussing
            // operations conditional on later polls.
            p.execution.poll.is_some(),
            // Keep the loop-setup proof when the same occurrence
            // was also proved as a generic into_iter call. It carries
            // the exact argument slot through deduplication.
            !loop_marks.contains(&p.node()),
            !matches!(p.domain().mark, MarkRef::Arrow(_)),
            p.node(),
            p.order(),
        )
    });
    let direct: BTreeSet<_> = proofs
        .iter()
        .filter(|p| matches!(p.fact(), Fact::End { link: None, .. }))
        .map(|p| p.key())
        .collect();
    proofs.retain(|p| {
        !matches!(p.fact(), Fact::End { link: Some(_), .. }) || !direct.contains(&p.key())
    });
    // Append only marks with a proof, then seal the complete
    // geometry as the reference document for attachment replay.
    let mut reserved = BTreeSet::new();
    proofs.retain(|p| {
        if p.node() < extra.first {
            reserved.insert(p.key());
            return true;
        }
        let (a, b) = templates::render(p);
        if a.split_whitespace().count() > 25 || b.split_whitespace().count() > 25 {
            log.gaps
                .push(json!({"panel":panel,"reason":"word limit","evidence":p.key()}));
            return false;
        }
        reserved.insert(p.key())
    });
    let expanded = if extra.timeline {
        log.field_writes.extend(extra.alternatives.fields.values().map(|p| json!(p)));
        Some(extra.layout(xml, &doc, &mut proofs, columns, tcx, facts,tokens)?)
    } else {
        None
    };
    let parsed = expanded
        .as_deref()
        .map(Document::parse)
        .transpose()
        .map_err(|_| "invalid added marks")?;
    let xml = expanded.as_deref().unwrap_or(xml);
    let doc = parsed.as_ref().unwrap_or(&doc);
    let nodes = if parsed.is_some() {
        doc.descendants().filter(|n| n.is_element()).collect()
    } else {
        nodes
    };
    proofs.retain(|p| {
        if p.node()!=usize::MAX{return true}
        log.gaps.push(json!({"panel":panel,"reason":"no related visible surface","body":p.domain().body.def_index(),
            "evidence":p.key(),"fact":p.fact(),"route":format!("{:?}",p.route()),"words":templates::render(p).0}));
        false
    });
    if panel=="timeline"{
        let ids=bodies.iter().map(|b|(b.function.body.index.as_u32(),b.function.body.expect_local())).collect();
        verify::common_scope_ends(tcx,&ids,&mut proofs,&nodes);
        verify::consequences::order_dots(&mut proofs);
        verify::before_lender::folded(&mut proofs);
    }
    // The move consequence already names the source and effect.
    // Merge an otherwise identical source-only move on this same
    // dot. Never absorb an arrow, another visit or a named recipient.
    let consumed:BTreeSet<_>=proofs.iter().filter_map(|p|{
        let Fact::Consumed{source,..}=p.fact() else{return None};
        let MarkWitness::Point(Cut::At(a))=p.domain().witness else{return None};
        Some((p.domain().body.def_index(),p.node(),a,source.id.clone()))
    }).collect();
    proofs.retain(|p|{
        let Fact::Move{source,to:Destination::Unspecified,..}=p.fact() else{return true};
        let MarkWitness::Point(Cut::At(a))=p.domain().witness else{return true};
        !consumed.contains(&(p.domain().body.def_index(),p.node(),a,source.id.clone()))
    });
    // A storage end can acquire its final exit node during layout.
    // Preserve that more specific account when it covers the very
    // same result write and StorageDead on this dot. A separate
    // shared brace still needs its own account of the alternatives.
    let placed_ends: BTreeSet<_> = proofs.iter().filter_map(|p| {
        let Fact::StorageEnd{place,..} = p.fact() else {return None};
        let MarkWitness::Point(Cut::At(end)) = p.domain().witness else {return None};
        Some(p.execution.early_exits.iter().map(move |&(_,_,write)|
            (p.domain().body.def_index(),p.node(),place.id.clone(),write,end)))
    }).flatten().collect();
    proofs.retain(|p| {
        let Some(exit) = &p.execution.bound_exit else {return true};
        let Fact::StorageEnd{place,..} = p.fact() else {return true};
        !placed_ends.contains(&(p.domain().body.def_index(),p.node(),place.id.clone(),exit.departure,exit.end))
    });
    // Layout may merge a newly proved parameter move with an existing
    // later event. Order the merged poll marks by MIR reverse postorder
    // within the frame, preserving ties and the earlier receipt.
    if proofs.iter().any(|p|p.execution.poll.is_some()){
        proofs.sort_by_key(|p|p.execution.poll.as_ref().map(|_|(p.domain().body.def_index(),p.node(),p.execution.order)));
    }
    // Each or-pattern handoff already states what arrived in the
    // binding. Match the exact definition, alternative and physical dot.
    let alternative_receipts:BTreeSet<_>=proofs.iter().filter_map(|p|{
        let Fact::Handoff{delivery}=p.fact() else{return None};
        let Recipient::Binding{dest,..}=&delivery.destination else{return None};
        let MarkWitness::Point(Cut::At(at))=p.domain().witness else{return None};
        (delivery.or_pattern.is_some() && !delivery.source_side &&
            delivery.read==at && p.execution.poll.is_none() &&
            templates::render(p).0.split_whitespace().count()<=25 &&
            templates::render(p).1.split_whitespace().count()<=25)
            .then_some((p.node(),p.domain().body.def_index(),at,dest.id.clone()))
    }).collect();
    proofs.retain(|p|{
        let Fact::Store{dest,..}=p.fact() else{return true};
        let MarkWitness::Point(Cut::At(at))=p.domain().witness else{return true};
        !alternative_receipts.contains(&(p.node(),p.domain().body.def_index(),at,dest.id.clone()))
    });
    verify::lifetimes::expand(&mut proofs);
    let mut claimed = BTreeSet::new();
    let mut occupied = BTreeMap::new();
    let mut failed = BTreeMap::new();
    // A coroutine body may explain a future only after a separate
    // direct call receipt proves its exact creation and destination.
    let creations:BTreeSet<_>=proofs.iter().filter_map(|p|{
        let Fact::Result{dest,via:ResultPath::Whole,..}=p.fact() else{return None};
        let [at]=p.route() else{return None};
        Some((p.domain().body.def_index(),(at.block.as_u32(),at.statement_index as u32),dest.id.clone()))
    }).collect();
    // For the same written method, present its argument loan before
    // the result received on return. Both can share the call icon.
    proofs.sort_by_key(|p| p.execution.message.is_some()
        && matches!(p.fact(), Fact::Result { via: ResultPath::Whole, .. }));
    // A name-only hover is a fallback. A callee's proof can occupy
    // the caller's icon before or after the parent body is visited.
    proofs.sort_by_key(|p|matches!(p.fact(),Fact::Caption{label:verify::captions::Label::Function{..}}));
    for p in proofs {
        if matches!(p.fact(),Fact::Caption{label:verify::captions::Label::Function{..}}) && occupied.contains_key(&p.node()){
            continue
        }
        let surface_body=if let Fact::Drop{decision:DropDecision::Inside{future:Some((caller,create,dest,_)),..},..}=p.fact(){
            let on_destination=nodes[p.node()].attribute("data-hash").and_then(|s|s.parse().ok())
                .and_then(|h|columns.get(&h)).is_some_and(|(body,places)|body==caller && places.contains(dest));
            if !on_destination || !creations.contains(&(*caller,*create,dest.clone())){continue}
            *caller
        }else if let Some(c)=p.capture(){
            // Nested bodies may speak on the same parent column. The
            // capture proof identifies the *physical* owner, not the
            // body of the invocation whose operation we describe.
            if !c.through.is_empty() && !nodes[p.node()].attribute("data-hash")
                .and_then(|s|s.parse().ok()).and_then(|h|columns.get(&h))
                .is_some_and(|(body,places)|*body==c.outer && places.contains(&c.column)){continue}
            c.outer
        }else{p.domain().body.def_index()};
        // Parent capture and later execution are independent. Never
        // interleave their MIR orders on a single surface.
        if !matches!(p.fact(),Fact::Caption{label:verify::captions::Label::Frame{..}|verify::captions::Label::ClosureInput{..}}) && occupied
            .get(&p.node())
            .is_some_and(|b| *b != surface_body)
            || !claimed.insert(p.key())
        {
            continue;
        }
        let (e, b) = templates::render(&p);
        if e.split_whitespace().count() > 25 || b.split_whitespace().count() > 25 {
            log.gaps
                .push(json!({"panel":panel,"node":p.node(),"reason":"word limit"}));
            continue;
        }
        occupied.entry(p.node()).or_insert(surface_body);
        log.printed.push(p);
    }
    verify::break_inputs::join(&mut log.printed,first,&nodes);
    join_future_receipts(&mut log.printed,first);
    templates::combine(&mut log.printed[first..]);
    if panel=="timeline"{
        let ids=bodies.iter().map(|b|(b.function.body.index.as_u32(),b.function.body.expect_local())).collect();
        verify::common_empty_drops(tcx,&ids,&mut log.printed[first..]);
        verify::end_origin::guard_ends(tcx,&ids,&mut log.printed[first..]);
        verify::scope_exit::pair(tcx,&ids,&mut log.printed,first);
        verify::book_scope::arrange(&nodes,&mut log.printed[first..]);
    }
    if panel=="timeline"{verify::copy_trait::explain(&mut log.printed,first)}
    if panel=="timeline"{
        verify::overwrite::arrange(&mut log.printed[first..]);
        verify::receiver_order::arrange(&nodes, &mut log.printed[first..]);
        verify::overwrite::writes_before_ends(&mut log.printed[first..]);
        verify::captions::related(&nodes,columns,&mut log.printed,first);
        verify::receiver_order::after_captions(&nodes, &mut log.printed, first);
        verify::captions::group_pairs(&mut log.printed,first);
        marks::consecutive_calls(&nodes, &mut log.printed[first..]);
        verify::receiver_order::shared_calls(&nodes, &mut log.printed, first);
        verify::short_guard::continuations(&mut log.printed, first, &mut failed);
        // Receiver order decides which proof introduces the heading.
        templates::shared_lazy_heading(&mut log.printed[first..]);
    }
    // Do not re-plan from a smaller set of facts. In particular, a
    // different proof must never take over a rejected physical mark.
    // Each retry removes a nonempty set, including any linked captions,
    // then reconstructs the two styles and their independent grants.
    let gaps = log.gaps.len();
    let mut withheld = BTreeMap::new();
    loop {
        if !failed.is_empty() {
            verify::recovery::discard(&mut log.printed, first, &mut failed)?;
            log.records.truncate(first);
            log.gaps.truncate(gaps);
            for (i, reason) in failed {
                let mark = nodes[i].attribute("data-rv-id").unwrap_or("(unlabeled)");
                log.errors.push(format!("{panel} node {i} ({mark}): {reason}"));
                withheld.insert(i, reason);
            }
        }
        let mut expected = BTreeMap::<usize, Print>::new();
        // One arm heading can scope an entire mark. Never infer shared
        // scope from identical prose, or across an intervening other
        // path. Compare MIR body, directed edge and the whole certificate.
        let mut heads=BTreeMap::new();
        let mut mixed=BTreeSet::new();
        let mut separate = verify::receiver_order::copied_loans(&nodes, &log.printed, first);
        // A break may refer back to a move on the dot for an earlier call.
        // A heading only on the borrow leaves the later loss of access
        // sounding unconditional. A physical dot has one common heading
        // or separate headings on all its proofs, including the move.
        let prior: BTreeSet<_> = log.printed[first..].iter().filter_map(|p| {
            p.execution.prior_transfer.as_ref()?;
            let Fact::Move { source, .. } = p.fact() else { return None };
            let MarkWitness::Point(Cut::At(at)) = p.domain().witness else { return None };
            Some((p.domain().body.def_index(), p.arm()?, at, &source.id))
        }).collect();
        for (id,p) in log.printed.iter().enumerate().skip(first) {
            let head=*heads.entry(p.node()).or_insert(id);
            let a=&log.printed[head];
            if let (Fact::Borrow { loan, .. }, Fact::Consumed { source, .. },
                    Some(arm), MarkWitness::Point(Cut::At(at))) =
                (a.fact(), p.fact(), p.arm(), &p.domain().witness)
            {
                if source.id.contains(&loan.source.id) &&
                    prior.contains(&(p.domain().body.def_index(), arm, *at, &source.id)) {
                    separate.insert(p.node());
                }
            }
            if p.arm().is_none() || a.arm()!=p.arm() || p.cue()!=a.cue()
                || p.domain().body.def_index()!=a.domain().body.def_index()
                || p.cue().is_none() || (id != head && separate_clause(a,p))
                || templates::prefix(a)!=templates::prefix(p) || templates::prefix(p).is_none() {
                mixed.insert(p.node());
            }
        }
        // A long path can be the same witness for scores of columns.
        // Memoize only its exact Debug encoding, by body and full structural
        // value. Keep independent tables for emission and validation.
        let mut encoded = BTreeMap::new();
        for (id,p) in log.printed.iter().enumerate().skip(first) {
            let head=heads[&p.node()];
            let anchor=(id!=head && !mixed.contains(&p.node()) && !separate.contains(&p.node())).then_some(head);
            let (range,brief)=expected.entry(p.node()).or_default().append(p,id,anchor.is_some());
            log.records.push(record(p,id,nodes[p.node()],panel,range,brief,anchor,&mut encoded));
        }
        let mut out = String::with_capacity(xml.len());
        let mut pos = 0;
        for (i, n) in nodes.iter().enumerate() {
            for a in n.attributes() {
                let replacement = if a.name() == TEXT {
                    if let Some(p) = expected.get(&i) {
                        p.attrs()
                    } else {
                        log.gaps.push(json!({"panel":panel,"node":i,"mark":n.attribute("data-rv-id"),"role":n.attribute("data-rv-kind"),
                            "questions":unanswered.get(&i),"reason":withheld.get(&i).copied().unwrap_or(
                                if planned.contains(&i){"no distinct proof"}else{"no supported home"})}));
                        String::new()
                    }
                } else if a.name() == "class"
                    && !expected.contains_key(&i)
                    && a.value().split_whitespace().any(|v| matches!(v,"tooltip-trigger"|"fn-trigger"))
                {
                    format!(r#"class="{}""#, escape(&inactive(a.value())))
                } else if PRIVATE.contains(&a.name()) {
                    String::new()
                } else {
                    continue;
                };
                out.push_str(&xml[pos..a.range().start]);
                out.push_str(&replacement);
                pos = a.range().end;
            }
        }
        out.push_str(&xml[pos..]);
        // Generate the audit grants from the sealed proofs in a second pass.
        // Recompute both ranges independently of the serializer's cursor.
        let mut granted = vec![];
        let mut checked = BTreeMap::new();
        let mut offsets = BTreeMap::<_, (usize, usize)>::new();
        for (i, p) in log.printed.iter().enumerate().skip(first) {
            let (a, c) = offsets.entry(p.node()).or_default();
            let anchor=if *a!=0 && !separate.contains(&p.node()) && p.arm().is_some() && templates::prefix(p).is_some()
                && p.cue().is_some() {
                let same=|r:&verify::Proven|r.node()==p.node();
                let mut all=log.printed[first..].iter().filter(|r|same(r)).enumerate();
                let start = log.printed[first..i].iter().find(|r|same(r)).unwrap();
                if all.all(|(pos,r)| (pos == 0 || !separate_clause(start,r))
                    && r.domain().body.def_index()==p.domain().body.def_index()
                    && r.arm()==p.arm() && r.cue()==p.cue() && templates::prefix(r)==templates::prefix(p)){
                    log.printed[first..i].iter().position(same).map(|n|first+n)
                }else{None}
            }else{None};
            let (e,b)=templates::sentence(p,anchor.is_some());
            granted.push(record(
                p,
                i,
                nodes[p.node()],
                panel,
                [*a, *a + e.len()],
                [*c, *c + b.len()],
                anchor,
                &mut checked,
            ));
            *a += e.len() + 1;
            *c += b.len() + 1;
        }
        #[cfg(test)]
        if panel == "timeline" && withheld.is_empty() {
            // Damage only the submitted XML. Use a specific witness to
            // exercise transitive failures across different marks.
            let inject = |phase| bodies.iter().any(|b|
                crate::injected(phase, &tcx.def_path_str(b.function.body)));
            if inject("mark") || inject("formatting") || inject("related") {
                let intro = granted.iter().find(|r| r["phrase"] == "PatternReference").unwrap();
                let target = if inject("related") {
                    let original = granted.iter()
                        .find_map(|r| r["fact"]["label"]["Related"]["original"].as_u64()).unwrap();
                    granted.iter().find(|r| r["id"] == original).unwrap()
                } else if inject("formatting") {
                    let end = granted.iter().find(|r|
                        r["node"] == intro["node"] && r["phrase"] == "PatternEnds").unwrap();
                    granted.iter().find(|r| r["fact"]["kind"] == "Borrow"
                        && r["fact"]["loan"] == end["fact"]["loan"]).unwrap()
                } else { intro };
                let node = target["node"].as_u64().unwrap() as usize;
                let key = format!(r#"{IDS}="{}""#, expected[&node].ids);
                assert!(out.contains(&key));
                out = out.replacen(&key, &format!(r#"{IDS}="invalid""#), 1);
            }
            if inject("structure") {
                out.push_str("<svg/>");
            }
        }
        let sent = &log.records[first..];
        match audit(doc, &out, &granted, sent) {
            Ok(()) => return Ok(out),
            Err(reason) => {
                failed = rejections(doc, &out, &granted, sent)?;
                if failed.is_empty() {
                    return Err(reason);
                }
            }
        }
    }
}

fn record<'a>(
    p: &'a verify::Proven,
    id: usize,
    n: roxmltree::Node<'_, '_>,
    panel: &str,
    range: [usize; 2],
    brief: [usize; 2],
    anchor:Option<usize>,
    encoded: &mut BTreeMap<(u32, &'a MarkWitness), String>,
) -> Value {
    let d = p.domain();
    let witness = encoded.entry((d.body.def_index(), &d.witness))
        .or_insert_with(|| format!("{:?}", d.witness)).as_str();
    let label = templates::prefix(p);
    let shared=anchor.is_some() || p.execution.shared_frontier;
    let short_label=label.as_deref().map(|s|templates::brief_prefix(p,s));
    let (explain, short) = templates::sentence(p,anchor.is_some());
    let start=if shared{0}else{range[0]};
    let mut row=json!({"id":id,"explain":explain,"brief":short,"node":p.node(),"panel":panel,"mark":n.attribute("data-rv-id"),
            "role":n.attribute("data-rv-kind"),"body":d.body.def_index(),"home":format!("{:?}",d.mark),
            "view":format!("{:?}",d.view),"window":format!("{:?}",d.window),"witness":witness,
            "route":p.route().iter().map(|at|format!("{at:?}")).collect::<Vec<_>>(),
            "last_read":p.last_read.map(|l|format!("{l:?}")),"departure":p.departure.map(|a|format!("{a:?}")),
            "delivery":p.delivery().map(|at|format!("{at:?}")),"order":p.order(),"context":format!("{:?}",p.context()),"evidence":p.evidence(),
            "arm":p.arm().map(|(a,b)|format!("{a:?} -> {b:?}")),
            "contrast":p.contrast,"approach":p.approach.map(|(a,b)|format!("{a:?} -> {b:?}")),"both":p.both,"capture":p.capture(),"expansion":p.expansion,"cue":p.cue(),"label":label,"scope_anchor":anchor,"qualifier":label.as_ref().map(|s|[start,start+s.len()]),
            "drop_regions":p.execution.drop_regions,"moved_string":p.execution.moved_string,
            "capture_moved":p.execution.capture_moved.map(|x|format!("{x:?}")),
            "mutable_owner":p.execution.mutable_owner,
            "exclusive":p.execution.exclusive,
            "assignment_order":p.execution.assignment_order,
            "completion":p.execution.completion.as_ref().map(|q|json!({
                "fact":q.fact(),"witness":format!("{:?}",q.domain().witness),"body":q.domain().body.def_index(),
                "evidence":q.evidence()})),
            "phrase":p.execution.phrase,"brief_qualifier":short_label.map(|s|if shared{[0,s.len()]}else{[brief[0],brief[0]+s.len()]}),"fact":p.fact(),"range":range,"brief_range":brief});
    if p.execution.shared_frontier {row["shared_frontier"]=json!(true)}
    if p.execution.joined_payload {row["joined_payload"]=json!(true)}
    if p.execution.shared_frontier ||
        matches!(p.execution.phrase,Some(templates::Phrase::Input(_)|templates::Phrase::Coerced{..}|templates::Phrase::Pointer)) ||
        (p.execution.phrase.is_some() && matches!(p.fact(),Fact::Activate{..}|Fact::End{..})) || anchor.is_some(){
        row["standalone"]=json!(templates::hover(p));
    }
    if short_label!=label.as_deref(){row["brief_label"]=json!(short_label)}
    if let Some(end)=p.execution.scope_end {row["scope_end"]=json!(format!("{end:?}"))}
    if let Some(handle)=p.execution.drop_handle {row["drop_handle"]=json!(handle)}
    if let Some(verify::PassHeading::GuardFailed(line)) = p.execution.pass_heading {
        row["retry_guard"] = json!(line);
    }
    if let Some(d) = &p.execution.guard_departure {
        row["guard_departure"] = json!(d);
    }
    if let Some(d) = &p.execution.branch_description {
        row["branch_description"] = json!(d);
    }
    if let Some(earlier)=p.execution.copy_again {
        row["copied_before"]=json!(format!("{earlier:?}"));
    }
    if let Some(order) = &p.execution.drop_sequence {
        row["drop_sequence"] = json!(order);
    }
    if let Some(pair) = &p.execution.guard_exits {
        row["guard_exits"] = json!(pair);
    }
    if let Some(local) = p.execution.arm_local_exit {
        row["arm_local_exit"] = json!(local.as_u32());
    }
    if let Some(at) = p.execution.jump_origin {
        row["jump_origin"] = json!(format!("{at:?}"));
    }
    if let Some(here) = p.execution.jump_here {
        row["jump_here"] = json!(here);
    }
    if let Some(jump) = p.execution.jump_dot {
        row["jump_dot"] = json!(jump);
        row["owner_row"] = json!(n.attribute("data-rv-line").and_then(|s| s.parse::<usize>().ok()));
    }
    if matches!(p.fact(), Fact::Caption { label: verify::captions::Label::Related { component: Some(_), .. } }) {
        row["component_row"] = json!(n.attribute("data-rv-line").and_then(|s| s.parse::<usize>().ok()));
    }
    if let Some(pair)=p.execution.break_values {row["break_values"]=json!(pair.map(|x|format!("{x:?}")))}
    if let Some(hash)=n.attribute("data-hash").and_then(|s| s.parse::<u64>().ok()){
        row["column_hash"]=json!(hash)
    }
    if !p.execution.drop_suffix.is_empty(){row["drop_suffix"]=json!(p.execution.drop_suffix)}
    if p.execution.empty_drop{row["empty_drop"]=json!(true)}
    if let Some(value)=p.execution.definite_drop{row["definite_drop"]=json!(value)}
    if let Some(receipt)=&p.execution.called {row["called"]=json!(receipt)}
    if let Some(input)=&p.execution.supplied {row["supplied"]=json!(input)}
    if let Some(fields) = p.execution.boxed_fields {
        row["boxed_fields"] = json!(fields.map(|at| format!("{at:?}")));
    }
    if let Some(ty)=p.execution.packed_type {row["packed_type"]=json!(ty)}
    if let Some(link)=&p.execution.component_move {row["component_move"]=json!(link)}
    if let Some(link)=&p.execution.pointer_input {row["pointer_input"]=json!(link)}
    if let Some(link)=&p.execution.expanded_try{row["expanded_try"]=json!(link)}
    if let Some(e)=&p.execution.overwrite{row["overwrite"]=json!(e)}
    if let Some(n)=p.execution.reassignment{row["reassignment"]=json!(n)}
    if let Some(e)=&p.execution.end_origin {row["end_origin"]=json!(e)}
    if let Some(line)=p.execution.earlier_issue {row["earlier_issue"]=json!(line)}
    if let Some(link)=&p.execution.interval{row["interval"]=json!(link)}
    if let Some(bound)=&p.execution.tracking_cut{row["tracking_cut"]=json!(bound)}
    if p.execution.show_temporary_position{row["show_temporary_position"]=json!(true)}
    if let Some(link)=&p.execution.reborrow{row["reborrow"]=json!(link)}
    if let Some(next)=&p.execution.next_call{row["next_call"]=json!(next)}
    if let Some(input)=&p.execution.static_ref{row["static_ref"]=json!(input)}
    if let Some(next)=&p.execution.next_move{row["next_move"]=json!(next)}
    if let Some(call)=&p.execution.consumed_call{row["consumed_call"]=json!(call)}
    if p.execution.addition{row["addition"]=json!(true)}
    if p.execution.addition_input{row["addition_input"]=json!(true)}
    if p.execution.closure_result{row["closure_result"]=json!(true)}
    if p.execution.closure_body { row["closure_body"] = json!(true); }
    if let Some(place)=&p.execution.consumed_place{row["consumed_place"]=json!(place)}
    if p.literal_input(){row["literal_input"]=json!(true)}
    if let Some(owner)=&p.execution.result_owner{row["result_owner"]=json!(owner)}
    if let Some(loan)=p.execution.shared_target{row["shared_target"]=json!(loan)}
    if !p.execution.parts.is_empty(){row["parts"]=json!(p.execution.parts)}
    if let Some(e)=&p.execution.dispatch{row["dispatch"]=json!(e)}
    if let Some(e)=&p.execution.retained_slice{row["retained_slice"]=json!(e)}
    if let Some(e)=p.execution.aggregate_drop{row["aggregate_drop"]=json!(e)}
    if p.execution.concrete_part{row["concrete_part"]=json!(true)}
    if let Some(e)=p.execution.terminal_drop{row["terminal_drop"]=json!(format!("{e:?}"))}
    if let Some(e)=p.execution.selected_payload{row["selected_payload"]=json!(format!("{e:?}"))}
    if let Some(e)=p.execution.stale_drop{row["separate_return"]=json!(format!("{e:?}"))}
    if let Some(name) = &p.execution.empty_temporary {
        row["empty_temporary"] = json!(name);
    }
    if let Some(old) = &p.execution.prior_variant {
        match old {
            verify::PriorVariant::Empty { name, installed, sites } => {
                row["empty_replacement"] = json!(true);
                row["old_variant"] = json!(name);
                if *installed {
                    row["installed_before_write"] = json!(sites.iter().map(|q|format!("{q:?}")).collect::<Vec<_>>());
                }
            }
            verify::PriorVariant::Uncertain => row["old_resource_conditional"] = json!(true),
        }
    }
    if p.execution.undropped{row["undropped"]=json!(true)}
    if let Some(e)=&p.execution.empty_tag{row["empty_tag"]=json!(e)}
    if let Some(e)=p.execution.variant_gate{row["variant_gate"]=json!(e)}
    if let Some(e)=&p.execution.cleanup_end{row["cleanup_end"]=json!(e)}
    if let Some(e)=&p.execution.input_drop{row["input_drop"]=json!(e)}
    if let Some(e)=&p.execution.input_end{row["input_end"]=json!(e)}
    if let Some(pending) = &p.execution.pending_reference { row["pending_reference"] = json!(pending); }
    if let Some(pair) = &p.execution.pattern_loan { row["pattern_loan"] = json!(pair); }
    if let Some(pair) = &p.execution.simultaneous_loan { row["simultaneous_loan"] = json!(pair); }
    if let Some(c)=p.execution.capture_loan{row["capture_loan"]=json!(c)}
    if let Some(end) = p.execution.owner_after_call {
        row["owner_after_call"] = json!(format!("{end:?}"));
    }
    if let Some(v) = &p.execution.field_borrows {
        row["field_borrows"] = json!(v);
    }
    if let Some(c)=&p.execution.completed_method{row["completed_method"]=json!(c)}
    if let Some(gap)=&p.execution.field_gap{row["field_gap"]=json!(gap)}
    if let Some(ref test)=p.execution.comparison{row["comparison"]=json!(test)}
    if let Some(at)=p.execution.guard_copy{row["guard_copy"]=json!(format!("{at:?}"))}
    if let Some(v) = &p.execution.return_operand { row["return_operand"] = json!(v); }
    if let Some(exit) = &p.execution.bound_exit { row["bound_exit"] = json!(exit); }
    if let Some(test) = &p.execution.guarded_move { row["guarded_move"] = json!(test); }
    if let Some(lines) = p.execution.match_write { row["match_write"] = json!(lines); }
    if !p.execution.early_exits.is_empty() || p.execution.bound_returns.is_some(){
        // A short caption can label arrivals by stage rather than by line.
        // Preserve the complete set of return writes in the structured log.
        use verify::scope_exit::BoundReturns;
        let mut exits=p.execution.early_exits.clone();
        match p.execution.bound_returns.as_deref(){
            Some(BoundReturns::Later(bound))=>{
                exits.extend_from_slice(bound);
                exits.sort_unstable();
            }
            Some(BoundReturns::ByStage(all))=>exits.clone_from(all),
            _=>{}
        }
        row["early_exits"]=json!(exits.iter().map(|&(l,q,a)|(l,q,format!("{a:?}"))).collect::<Vec<_>>());
        row["on_exit_row"]=json!(p.execution.on_exit_row);
    }
    if let Some(ref field)=p.execution.real_partial{row["real_partial"]=json!(field)}
    if let Some(join) = &p.execution.loop_join {
        row["loop_join"] = json!({
            "rows": join.lines, "points": join.points.map(|q| format!("{q:?}"))
        });
    }
    if let Some(sites) = p.execution.bypass_assignment {
        row["bypass_assignment"] = json!(sites.map(|q|format!("{q:?}")));
    }
    if let Some(sites) = p.execution.block_join {
        row["block_join"] = json!(sites.map(|q|format!("{q:?}")));
    }
    if let Some((line, at, stop)) = p.execution.closing_move {
        row["closing_move"] = json!([line, format!("{at:?}"), format!("{stop:?}")]);
    }
    if !p.execution.exclusive_moves.is_empty(){row["exclusive_moves"]=json!(p.execution.exclusive_moves)}
    if p.execution.one_moved {row["one_moved"]=json!(true)}
    if p.execution.retained_box {row["retained_box"]=json!(true)}
    if let Some(v)=&p.execution.variant_pairs {row["variant_pairs"]=json!(v)}
    if let Some(joined)=&p.execution.joined {row["joined_receiver"]=json!(joined)}
    if let Some(pair)=&p.execution.literal_tests {row["literal_tests"]=json!(pair)}
    if let Some(test)=&p.execution.local_test {row["local_test"]=json!(test)}
    if let Some((action,report))=p.execution.message{
        row["assertion_message"]=json!({"action":format!("{action:?}"),"report":format!("{report:?}")});
    }
    if let Some((mac,def,eq))=p.execution.asserted_equality {
        row["tested_equality"]=json!({"macro":mac,"comparison":format!("{def:?}"),"equal":eq});
    }
    if let Some((n,passed,view,at))=p.execution.guard_pattern {
        row["guard_pattern"]=json!({"pattern":n,"passes":passed,"view":format!("{view:?}"),"binding":format!("{at:?}")});
    }
    if let Some(a)=&p.execution.guard_argument{
        row["guard_argument"]=json!(a)
    }
    if let Some((view,x))=&p.execution.guard_writes {
        row["guard_writes"]=json!({"view":format!("{view:?}"),"binding":x});
    }
    if let Some(v)=&p.execution.prior_transfer {row["prior_transfer"]=json!(v)}
    if p.execution.exhaustive_pair {row["exhaustive_pair"]=json!(true)}
    match p.execution.conditional_fields.as_slice() {
        [] => {}
        [one] => row["conditional_field"]=json!(one),
        group => row["conditional_fields"]=json!(group),
    }
    if let Some(mac)=p.execution.assertion_end{row["assertion_end"]=json!(mac)}
    if !p.execution.moved_elements.is_empty(){row["moved_elements"]=json!(p.execution.moved_elements)}
    if p.execution.test_borrow{row["test_borrow"]=json!(true)}
    if p.execution.destructuring{row["destructuring"]=json!(true)}
    if let Some(r)=&p.execution.refill{row["refill"]=json!(r)}
    if let Some(t)=&p.execution.result_type{row["result_type"]=json!(t)}
    if p.execution.return_copy {row["return_copy"]=json!(true)}
    if let Some(owner)=&p.execution.indexed_owner {row["indexed_owner"]=json!(owner)}
    if let Some(input)=&p.execution.input {row["input"]=json!(input)}
    if !p.execution.carriers.is_empty(){row["carriers"]=json!(p.execution.carriers)}
    if let Some(code)=&p.execution.operator_place{row["operator_place"]=json!(code)}
    if let Some(op)=&p.execution.written {row["written"]=json!(op)}
    if let Some(holder)=&p.execution.kept_by {row["kept_by"]=json!(holder)}
    if let Some(adj)=&p.execution.adjustment {row["adjustment"]=json!(adj)}
    if p.execution.element {row["element"]=json!(true)}
    if let Some(ids)=&p.execution.before_dot {row["before_dot"]=json!(ids)}
    row
}

// Typed SVG producers quote attributes with either delimiter. Work on
// the serialized input because the failing stage may be the XML parser.
/// Whether any mark of this panel has a caption.
pub(super) fn captioned(xml: &str) -> bool {
    xml.contains(&format!(" {TEXT}="))
}

pub(super) fn without_tooltips(xml: &str) -> String {
    let mut clean = xml.to_owned();
    for attr in [TEXT, BRIEF, IDS, BEFORE] {
        for quote in ['"', '\''] {
            let key = format!(" {attr}={quote}");
            while let Some(start) = clean.find(&key) {
                let from = start + key.len();
                let Some(length) = clean[from..].find(quote) else {break};
                clean.replace_range(start..from+length+1, "");
            }
        }
    }
    clean
}


// At construction the future itself receives the argument that its body
// drops. Join that condition to the caller's receipt.
fn join_future_receipts(printed:&mut Vec<verify::Proven>,first:usize){
    let mut joins=BTreeMap::new();
    let lines=&printed[first..];
    for (i,p) in lines.iter().enumerate(){
        let Fact::Drop{decision:DropDecision::Inside{
            future:Some((caller,creation,dest,_)),..},..}=p.fact() else{continue};
        let Some((j,_))=lines.iter().enumerate().find(|(_,q)|q.domain().body.def_index()==*caller
            && q.node()==p.node() && matches!(q.domain().witness,MarkWitness::Point(Cut::AfterNormal(at))
                if (at.block.as_u32(),at.statement_index as u32)==*creation)
            && matches!(q.fact(),Fact::Store{dest:x,origin:None,..} if &x.id==dest)
            && templates::prefix(q).is_none()) else{continue};
        joins.entry(j).or_insert(i);
    }
    if joins.is_empty(){return}
    let mut lines=printed.drain(first..).map(Some).collect::<Vec<_>>();
    for (receipt,condition) in joins{
        let q=lines[condition].take().unwrap();
        let p=lines[receipt].as_mut().unwrap();
        p.execution.completion=Some(Box::new(q));
        let (a,b)=templates::render(p);
        if a.split_whitespace().count()>25 || b.split_whitespace().count()>25{
            lines[condition]=p.execution.completion.take().map(|q|*q)
        }
    }
    printed.extend(lines.into_iter().flatten());
}
