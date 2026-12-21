//! The call icon and dot can meet at one pointer. Reconstruct the
//! precise instructions that supply them before sharing any words.
//! Use neither the spelling of the caption nor the glyph as evidence.
use super::*;

#[derive(Clone, Serialize)]
pub(in super::super::super) enum Receipt {
    Method {
        method: String,
        source: String,
        #[serde(serialize_with = "locations")]
        route: Vec<Location>,
    },
    Index {
        expr: String,
        source: String,
        #[serde(serialize_with = "locations")]
        route: Vec<Location>,
    },
}

impl Receipt {
    pub(in super::super::super) fn words(&self) -> (String, String) {
        match self{
            Self::Method{method,source,..}=>(
                format!("{method} borrows {source} immutably."),
                format!("Immutable borrow of {source} for {method}.")
            ),
            Self::Index{expr,source,..}=>(
                format!("Rust borrows {source} immutably for {expr}. Indexing returns a temporary reference."),
                format!("Immutable borrow of {source} for {expr}. Indexing returns a temporary reference.")
            )
        }
    }
}

pub(super) fn trigger(p: &Proven) -> bool {
    matches!(
        p.fact,
        Fact::Relay {
            mode: RelayMode::Reborrow { .. } | RelayMode::Method { how: Pass::Move, .. },
            ..
        } | Fact::Result {
            via: ResultPath::Scratch,
            ..
        }
    )
}

fn common(
    out: &[Proven],
    nodes: &[roxmltree::Node<'_, '_>],
    calls: &[usize],
    dots: &[usize],
) -> Option<()> {
    let icon = &out[*calls.first()?];
    let dot = &out[*dots.first()?];
    if !same_row(nodes[dot.node], nodes[icon.node])
        || icon.arm != dot.arm
        || calls.iter().any(|&i| out[i].node != icon.node)
        || dots.iter().any(|&i| out[i].node != dot.node)
        || calls.iter().chain(dots).any(|&i| {
            let p = &out[i];
            p.domain.body != icon.domain.body
                || p.arm != icon.arm
                || p.cue != icon.cue
                || p.capture.is_some()
                || p.execution.poll.is_some()
                || p.departure.is_some()
                || p.contrast.is_some()
                || p.approach.is_some()
                || p.execution.message.is_some()
        })
    {
        return None;
    }
    Some(())
}

fn indexed(out: &[Proven], calls: &[usize], dots: &[usize]) -> Option<Receipt> {
    let (&[i], &[j]) = (calls, dots) else {
        return None;
    };
    let (input, output) = (&out[i], &out[j]);
    let Fact::Borrow {
        loan,
        to:
            Some(Destination::Call {
                at,
                callee,
                argument: 1,
                ..
            }),
        usage: None,
        formatting: None,
    } = input.fact()
    else {
        return None;
    };
    let Fact::Result {
        callee: op,
        dest,
        via: ResultPath::Scratch,
    } = output.fact()
    else {
        return None;
    };
    let (Some(Written::Index(expr)), Some(Written::Index(other))) =
        (&input.execution.written, &output.execution.written)
    else {
        return None;
    };
    let (&[start, call], &[same]) = (input.route(), output.route()) else {
        return None;
    };
    let MarkWitness::Edge(returned, to) = output.domain.witness else {
        return None;
    };
    if loan.kind != LoanKind::Shared
        || loan.index.is_none()
        || !loan.source.id.projection.is_empty()
        || loan.reborrow_through.is_some()
        || loan.receiver.is_some()
        || loan.via.is_some()
        || dest.ty != Category::SharedRef
        || start.block != call.block
        || start.statement_index >= call.statement_index
        || input.domain.witness != MarkWitness::Point(Cut::At(start))
        || loan.issue != format!("{start:?}")
        || call != returned
        || call != same
        || *at != format!("{call:?}")
        || callee != op
        || op != "index"
        || expr != other
        || input.execution.phrase.is_some()
        || output.execution.phrase.is_some()
    {
        return None;
    }
    Some(Receipt::Index {
        expr: expr.clone(),
        source: loan.source.name.clone(),
        route: vec![start, call, to],
    })
}

// The dereference and the later method have separate typed call
// receipts. The same initial Ref must be on the dot and at the start
// of the checked chain on the icon.
fn method<'a>(input: &'a Proven, relay: &'a Proven) -> Option<(&'a Loan, &'a String, Location)> {
    let Fact::Borrow {
        loan,
        usage: None,
        formatting: None,
        ..
    } = input.fact()
    else {
        return None;
    };
    let Fact::Relay {
        mode:
            RelayMode::Reborrow {
                kind: LoanKind::Shared,
                source,
                ..
            },
        callee,
        receiver,
        argument: 1,
        ..
    } = relay.fact()
    else {
        return None;
    };
    let Some(Written::Method { method, .. }) = &relay.execution.written else {
        return None;
    };
    let &[issue, deref, _, invoke] = relay.route() else {
        return None;
    };
    let MarkWitness::Point(Cut::At(at)) = input.domain.witness else {
        return None;
    };
    if loan.kind != LoanKind::Shared
        || loan.receiver.is_some()
        || issue != at
        || source != &loan.source
        || issue.block != deref.block
        || issue.statement_index >= deref.statement_index
        || callee != "deref"
        || receiver != method
        || loan.issue != format!("{issue:?}")
        || !matches!(relay.domain.witness,MarkWitness::Edge(given,_) if given==deref)
        || input.execution.phrase.is_some()
        || relay.execution.phrase.is_some()
    {
        return None;
    }
    Some((loan, method, invoke))
}

fn question(out: &[Proven], calls: &[usize], dots: &[usize]) -> Option<Receipt> {
    let (&[relay], &[start, next, last]) = (calls, dots) else {
        return None;
    };
    let (loan, name, _) = method(&out[start], &out[relay])?;
    let (read, release) = (&out[next], &out[last]);
    let Fact::CallerBoundary {
        holder,
        boundary: Boundary::ThroughTry(d),
        ..
    } = release.fact()
    else {
        return None;
    };
    if &d.reborrow != loan
        || loan.reborrow_through.as_ref() != Some(holder)
        || !matches!(out[start].fact, Fact::Borrow { to: None, .. })
        || !matches!(read.fact(),Fact::DirectLimit{holder:h,..}if h==holder)
        || !matches!(read.execution.phrase, Some(templates::Phrase::TryRead))
        || !matches!(release.execution.phrase, Some(templates::Phrase::TryExit))
    {
        return None;
    }
    Some(Receipt::Method {
        method: name.clone(),
        source: loan.source.name.clone(),
        route: out[relay].route().to_vec(),
    })
}

pub(super) fn combine(
    nodes: &[roxmltree::Node<'_, '_>],
    out: &mut [Proven],
    calls: &[usize],
    dots: &[usize],
) -> Option<()> {
    common(out, nodes, calls, dots)?;
    let receipt = indexed(out, calls, dots).or_else(|| question(out, calls, dots))?;
    let targets = [dots[0], calls[0]];
    let before = targets.map(|i| templates::hover(&out[i]));
    for &i in &targets {
        out[i].execution.joined = Some(receipt.clone())
    }
    let a = templates::render(&out[targets[0]]);
    let b = templates::render(&out[targets[1]]);
    if a != b || a.0.split_whitespace().count() > 25 || a.1.split_whitespace().count() > 25 {
        for &i in &targets {
            out[i].execution.joined = None
        }
        return None;
    }
    // A related arrow can already echo this exact proof. Keep its
    // full receipt in sync with the dot and call. Never overwrite
    // a component-specific or independently shortened explanation.
    for p in out {
        let Fact::Caption {
            label: captions::Label::Related {
                original, explain, brief, component: None, ..
            },
        } = &mut p.fact else {
            continue;
        };
        let Some(i) = targets.iter().position(|k| k == original) else {
            continue;
        };
        if *explain == before[i].0 && *brief == before[i].1 {
            explain.clone_from(&a.0);
            brief.clone_from(&a.1);
        }
    }
    Some(())
}

pub(super) fn movement(out: &[Proven], calls: &[usize], dots: &[usize]) -> Option<String> {
    let (&[relay, send], &[start, end]) = (calls, dots) else {
        return None;
    };
    let (loan, name, produce) = method(&out[start], &out[relay])?;
    let Fact::Relay {
        mode: RelayMode::Direct(Pass::Move),
        callee,
        argument: 1,
        ..
    } = out[send].fact()
    else {
        return None;
    };
    let &[create, take] = out[send].route() else {
        return None;
    };
    if !input_of_relay(&out[start], &out[relay])
        || callee != name
        || create != produce
        || !matches!(out[end].fact(),Fact::End{loan:q,..} if q==loan)
        || !matches!(out[send].domain.witness,MarkWitness::Edge(at,_) if at==produce)
        || !matches!(out[end].domain.witness, MarkWitness::Edge(_, _))
        || ![send, start, end].iter().all(|&j| {
            let a = &out[j];
            a.cue == out[relay].cue && a.arm == out[relay].arm && a.execution.phrase.is_none()
        })
    {
        return None;
    }
    let (r1, before, _) = out[send].execution.visit?;
    let (r2, after, _) = out[end].execution.visit?;
    let (r3, argument) = out[send].execution.relay_use?;
    if r1 != r2
        || r2 != r3
        || before >= argument
        || argument > after
        || !out[send].context.contains(&Cut::At(take))
    {
        return None;
    }
    Some(format!("{end} {end}"))
}


// A method result can be consumed by a second call while the receiver
// loan still spans the use of the result. Both calls can be on the same
// line as the end (for example, a write in the surrounding macro).
// Supply exactly one insertion point for every action on this icon.
pub(super) fn method_moves(
    nodes: &[roxmltree::Node<'_, '_>],
    out: &[Proven],
    calls: &[usize],
    dots: &[usize],
) -> Option<String> {
    common(out, nodes, calls, dots)?;
    let mut remaining = dots.iter().copied().peekable();
    let mut releases = Vec::new();
    let mut prior = None;
    for &i in calls {
        let call = &out[i];
        let Fact::Relay {
            mode: RelayMode::Method { source, how: Pass::Move },
            callee, argument: 1, ..
        } = call.fact() else { return None };
        let &[issue, produce, take] = call.route() else { return None };
        let start = &out[remaining.next()?];
        let Fact::Reserve { loan, aggregate: None, slice_coercion: false } = start.fact()
            else { return None };
        let k = loan.index?;
        if loan.source != *source || loan.issue != format!("{issue:?}")
            || start.domain.witness != MarkWitness::Point(Cut::At(issue))
            || start.execution.receiver_step != Some((k, 0))
            || !matches!(call.domain.witness, MarkWitness::Edge(at, _) if at == produce)
        {
            return None;
        }
        // A last-read statement belongs at the original reborrow. It
        // neither activates the reservation nor releases the loan.
        if let Some(&j) = remaining.peek() {
            if let Fact::CallerBoundary { boundary: Boundary::Reborrow { issue: at, region }, .. } =
                out[j].fact()
            {
                if *at != loan.issue || *region != loan.region || out[j].last_read != Some(issue) {
                    return None;
                }
                remaining.next();
            }
        }
        let active = &out[remaining.next()?];
        let end_id = remaining.next()?;
        let end = &out[end_id];
        if !matches!(active.fact(), Fact::Activate { loan: q, method: Some(method),
            site: ActivationSite::Call } if q == loan && method.method == *callee)
            || active.route() != [issue, produce]
            || active.execution.receiver_step != Some((k, 1))
            || !matches!(end.fact(), Fact::End { loan: q, possible: None, .. } if q == loan)
            || !matches!(end.domain.witness, MarkWitness::Edge(_, _))
        {
            return None;
        }
        let (run, reserve, false) = start.execution.visit? else { return None };
        let (r, create, false) = active.execution.visit? else { return None };
        let (s, consume) = call.execution.relay_use?;
        let (t, release, true) = end.execution.visit? else { return None };
        if r != run || s != run || t != run
            || call.execution.visit != Some((run, create, true))
            || !(reserve < create && create < consume && consume <= release)
            || prior.is_some_and(|(prev, stop)| prev != run || stop >= reserve)
            || take == produce
        {
            return None;
        }
        prior = Some((run, release));
        releases.push(end_id.to_string());
    }
    (remaining.next().is_none() && !releases.is_empty()).then(|| releases.join(" "))
}
