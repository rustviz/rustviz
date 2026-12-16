//! Serialize both styles, then parse the final SVG again. Identity includes
//! geometry and site/occurrence tokens, not just a possibly shared rv-id.
use super::replay::*;
use super::*;
use roxmltree::Document;
use std::fmt::Write;
#[derive(Default)]
pub(super) struct Audit {
    pub records: Vec<Value>,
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
}

impl Print {
    fn append(&mut self, proof: &verify::Proven, id: usize) -> ([usize; 2], [usize; 2]) {
        let (e, b) = templates::render(proof);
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
        format!(
            r#"{TEXT}="{}" {BRIEF}="{}" {IDS}="{}""#,
            escape(&escape(&self.explain)),
            escape(&escape(&self.brief)),
            self.ids
        )
    }
}

pub(super) fn emit<'tcx>(
    tcx: TyCtxt<'tcx>,
    xml: &str,
    panel: &str,
    bodies: &[SingleBody],
    facts: &CrateFacts,
    log: &mut Audit,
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
            let len = plan.requests.len();
            plan.ask(i, *n);
            if plan.requests.len() > len {
                planned.insert(i);
            }
        }
    }
    let mut proofs = vec![];
    for p in plans.into_values() {
        let answers = verify::prove(
            tcx,
            p.facts.def_id.expect_local(),
            &p.requests,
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
    // An arrow takes priority for a transfer. The source dot can
    // still state a separately proved change, e.g. loss of access.
    proofs.sort_by_key(|p| {
        (
            p.capture().is_some(),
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
    let mut claimed = BTreeSet::new();
    let mut occupied = BTreeMap::new();
    let mut expected = BTreeMap::<usize, Print>::new();
    for p in proofs {
        // Parent capture and later execution are independent. Never
        // interleave their MIR orders on a single surface.
        if occupied
            .get(&p.node())
            .is_some_and(|b| *b != p.domain().body.def_index())
            || !claimed.insert(p.key())
        {
            continue;
        }
        let n = nodes[p.node()];
        let (e, b) = templates::render(&p);
        if e.split_whitespace().count() > 25 || b.split_whitespace().count() > 25 {
            log.gaps
                .push(json!({"panel":panel,"node":p.node(),"reason":"word limit"}));
            continue;
        }
        occupied.insert(p.node(), p.domain().body.def_index());
        let id = log.records.len();
        let (range, brief) = expected.entry(p.node()).or_default().append(&p, id);

        log.records.push(record(&p, id, n, panel, range, brief));
        log.printed.push(p);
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
                        "questions":unanswered.get(&i),"reason":if planned.contains(&i){"no distinct proof"}else{"no supported home"}}));
                    String::new()
                }
            } else if a.name() == "class"
                && !expected.contains_key(&i)
                && a.value().split_whitespace().any(|v| v == "tooltip-trigger")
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
    let mut offsets = BTreeMap::<_, (usize, usize)>::new();
    for (i, p) in log.printed.iter().enumerate().skip(first) {
        let (e, b) = templates::render(p);
        let (a, c) = offsets.entry(p.node()).or_default();
        granted.push(record(
            p,
            i,
            nodes[p.node()],
            panel,
            [*a, *a + e.len()],
            [*c, *c + b.len()],
        ));
        *a += e.len() + 1;
        *c += b.len() + 1;
    }
    audit(&doc, &out, &granted, &log.records[first..])?;
    Ok(out)
}

fn record(
    p: &verify::Proven,
    id: usize,
    n: roxmltree::Node<'_, '_>,
    panel: &str,
    range: [usize; 2],
    brief: [usize; 2],
) -> Value {
    let d = p.domain();
    let label = templates::prefix(p);
    let (explain, short) = templates::render(p);
    json!({"id":id,"explain":explain,"brief":short,"node":p.node(),"panel":panel,"mark":n.attribute("data-rv-id"),
            "role":n.attribute("data-rv-kind"),"body":d.body.def_index(),"home":format!("{:?}",d.mark),
            "view":format!("{:?}",d.view),"window":format!("{:?}",d.window),"witness":format!("{:?}",d.witness),
            "route":p.route().iter().map(|at|format!("{at:?}")).collect::<Vec<_>>(),
            "departure":p.departure.map(|a|format!("{a:?}")),
            "delivery":p.delivery().map(|at|format!("{at:?}")),"order":p.order(),"context":format!("{:?}",p.context()),"evidence":p.evidence(),
            "arm":p.arm().map(|(a,b)|format!("{a:?} -> {b:?}")),
            "contrast":p.contrast,"approach":p.approach.map(|(a,b)|format!("{a:?} -> {b:?}")),"both":p.both,"capture":p.capture(),"cue":p.cue(),"label":label,"qualifier":label.as_ref().map(|s|[range[0],range[0]+s.len()]),
            "brief_qualifier":label.as_ref().map(|s|[brief[0],brief[0]+s.len()]),"fact":p.fact(),"range":range,"brief_range":brief})
}
