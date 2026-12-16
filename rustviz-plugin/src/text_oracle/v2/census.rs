//! Score *events*, not wording. Match a contract obligation to a printed
//! occurrence once, by body, slot and MIR cut. No credit for a related
//! clause on the same row. This module never authorizes a sentence.
use super::*;

// A statement covering an exhaustive pair has two distinct member
// occurrences. Each member must pass the same check and can be used
// exactly once. Never count an unproved sibling just because one matched.
fn members(w: &MarkWitness) -> &[MarkWitness] {
    if let MarkWitness::Union(edges) = w {
        edges
    } else {
        std::slice::from_ref(w)
    }
}
// An input to a result-bearing call has its own normal edge.
// The direct wire has priority. Secondary edges can only match
// genuinely undrawn call-to-call results with no arrow of their own.
fn inputs(p: &verify::Proven) -> impl Iterator<Item = MarkWitness> + '_ {
    let (a, b) = match p.fact() {
        Fact::Result {
            via: ResultPath::WithInputs { first, second, .. },
            ..
        } => (Some(first), second.as_ref()),
        _ => (None, None),
    };
    a.into_iter()
        .chain(b)
        .map(|x| MarkWitness::Edge(x.call, x.normal))
}

fn reborrow(p: &verify::Proven) -> Option<&ReborrowSite> {
    match p.fact() {
        Fact::Borrow {
            usage: Some(BorrowUse::Argument { second, .. } | BorrowUse::Return { second, .. }),
            ..
        } => second.as_ref(),
        _ => None,
    }
}

fn matches_effect(
    c: &Value,
    p: &verify::Proven,
    witness: &MarkWitness,
    issues: &BTreeMap<(u32, u64), String>,
) -> bool {
    let e = &c["effect"];
    let d = p.domain();
    let Some((b, _)) = c["stmt"].as_str().and_then(|s| s.split_once('#')) else {
        return false;
    };
    if b.parse().ok() != Some(d.body.def_index()) {
        return false;
    }
    if let Fact::Parameter { dest, part: None } = p.fact() {
        return c["argument"] == json!(dest.id);
    }
    let xy = |l: Location| json!([l.block.as_u32(), l.statement_index]);
    let at = match *witness {
        MarkWitness::Point(c) => c.at(),
        MarkWitness::Edge(a, _) => a,
        _ => return false,
    };
    let occ = &e["occurrence"];
    if occ["at"] != xy(at) {
        return false;
    }
    if let Fact::Drop { exit, decision, .. } = p.fact() {
        let entry = match decision {
            DropDecision::Unwind { cleanup } => Some(cleanup.entry),
            _ => None,
        };
        if occ["exit"] != json!(exit) || occ["successor"] != json!(entry) {
            return false;
        }
    } else if !occ["exit"].is_null() {
        return false;
    }
    if c["rule"] == "CENSUS.RESULT" {
        if let Fact::Store {
            origin: Some(StoreOrigin::Vector { normal, .. } | StoreOrigin::Formatted { normal }),
            ..
        } = p.fact()
        {
            return xy(*normal) == occ["successor"]
                && matches!(
                    witness,
                    MarkWitness::Point(Cut::AfterNormal(_)) | MarkWitness::Edge(..)
                );
        }
        return matches!(p.fact(), Fact::Result { .. } | Fact::Relay { .. })
            && matches!(*witness,MarkWitness::Edge(_,to) if xy(to)==occ["successor"]);
    }
    let slot = &e["slot"];
    if let Fact::CallerBoundary {
        slot: caller,
        boundary: Boundary::ThroughTry(f),
        ..
    } = p.fact()
    {
        if at == f.end {
            // The caller and its direct reborrow have distinct
            // obligations at the residual cut. Both need the exact
            // occurrence and the reborrow needs its own issue ID.
            if e["role"] != "BorrowEnd" || occ["successor"] != xy(f.after) {
                return false;
            }
            return match slot["Loan"]["origin"].as_str() {
                Some("caller") => slot["Loan"]["loan"] == json!(caller),
                Some("borrowck") => {
                    slot["Loan"]["loan"] == json!(f.slot)
                        && issues.get(&(d.body.def_index(), f.slot as u64))
                            == Some(&f.reborrow.issue)
                }
                _ => false,
            };
        }
    }
    match (e["role"].as_str(), p.fact()) {
        (
            Some("Init"),
            Fact::Parameter {
                dest,
                part: Some(_),
            },
        ) => slot["Place"] == json!(dest.id),
        (
            Some("Move"),
            Fact::Move {
                source, operand, ..
            },
        )
        | (
            Some("Copy"),
            Fact::Copy {
                source, operand, ..
            },
        ) => slot["Place"] == json!(source.id) || slot["Operand"] == json!(operand),
        (Some("BorrowEnd"), Fact::CallerBoundary { slot: k, .. }) => {
            slot["Loan"]["origin"] == "caller"
                && slot["Loan"]["loan"] == json!(k)
                && match *witness {
                    MarkWitness::Edge(_, z) => xy(z) == occ["successor"],
                    MarkWitness::Point(Cut::At(_) | Cut::Before(_)) => occ["successor"].is_null(),
                    _ => false,
                }
        }
        (Some("Borrow"), Fact::Reserve { loan, .. } | Fact::Borrow { loan, .. })
        | (Some("BorrowEnd"), Fact::End { loan, .. }) => {
            if matches!(p.fact(), Fact::End { .. })
                && !matches!(*witness,MarkWitness::Edge(_,z) if xy(z)==occ["successor"])
            {
                return false;
            }
            let Some(k) = slot["Loan"]["loan"].as_u64() else {
                return false;
            };
            if let Some(second) = reborrow(p).filter(|s| s.at == at) {
                return e["role"] == "Borrow"
                    && slot["Loan"]["origin"] == "borrowck"
                    && p.route().get(1) == Some(&at)
                    && occ["successor"].is_null()
                    && issues.get(&(d.body.def_index(), k)) == Some(&format!("{at:?}"))
                    && second.index.is_none_or(|i| k == i as u64);
            }
            if let Fact::End {
                secondary: Some(second),
                ..
            } = p.fact()
            {
                if k == second.slot as u64 {
                    return e["role"] == "BorrowEnd"
                        && slot["Loan"]["origin"] == "borrowck"
                        && issues.get(&(d.body.def_index(), k))
                            == Some(&format!("{:?}", second.site.at))
                        && second.site.index.is_none_or(|i| i == second.slot);
                }
            }
            // A binary choice of calls has separate loans, unlike
            // two exits of one issue. Never use the opposite index.
            let loan = match &p.both {
                Some(pair) if members(&d.witness).get(1) == Some(witness) => &pair.second,
                _ => loan,
            };
            slot["Loan"]["origin"] == "borrowck"
                && match loan.index {
                    Some(i) => k == i as u64,
                    None => issues.get(&(d.body.def_index(), k)) == Some(&loan.issue),
                }
        }
        (
            Some("Drop"),
            Fact::Drop {
                place,
                temporary: false,
                ..
            },
        )
        | (
            Some("TempDrop"),
            Fact::Drop {
                place,
                temporary: true,
                ..
            },
        ) => slot["Place"] == json!(place.id),
        _ => false,
    }
}

// The older transport census overlaps the event census. Score it
// separately, conservatively: an actual delivery must name *both*
// endpoints and the precise read or producing call, including staging.
// Do not give credit for a source-only fact or a generic store.
fn delivered(t: &crate::facts::draw_model::transfers::Transfer, p: &verify::Proven) -> bool {
    use rustc_middle::mir::RETURN_PLACE;
    let pr = &t.proof;
    // A return directly from a selected arm has an exact proof on
    // its own read. A joined store with multiple definitions needs
    // separate evidence for which definition reached it.
    if t.alternative {
        let Some((source, slot)) = (match p.fact() {
            Fact::Move {
                source,
                to: Destination::Return,
                operand,
            }
            | Fact::Copy {
                source,
                to: Destination::Return,
                operand,
            } => Some((source, *operand)),
            _ => None,
        }) else {
            return false;
        };
        if t.how != "return"
            || !t.returned
            || t.pattern_alternative
            || pr.selected_by.is_some()
            || pr.selected.as_ref() != Some(&source.id)
            || pr.operand.is_some_and(|i| i != slot)
            || !pr.definitions.is_empty()
            || p.arm().is_none()
            || p.cue().is_none()
            || p.route().len() != 1
        {
            return false;
        }
    }
    if p.delivery().is_none() || p.delivery() != pr.final_at {
        return false;
    }
    let at = match p.domain().witness {
        MarkWitness::Point(Cut::At(x) | Cut::AfterNormal(x)) | MarkWitness::Edge(x, _) => x,
        _ => return false,
    };
    let whole = pr.destination_component.is_empty();
    let place = |d: &Named| {
        use crate::facts::value_flow::ReturnPart as R;
        if d.components.is_empty() {
            return whole && pr.store.as_ref() == Some(&d.id);
        }
        if pr.store != Some(PlaceId::local(d.id.local))
            || d.components.len() != pr.destination_component.len()
        {
            return false;
        }
        d.components
            .iter()
            .zip(&pr.destination_component)
            .all(|(part, expected)| match (part, expected) {
                (Component::Tuple(i), R::Tuple(j)) => i == j,
                (Component::Array { index, .. }, R::Array(i)) => index == i,
                (Component::Field { index, field, adt }, R::Field(i, t, f)) => {
                    index == i && adt == t && field == f
                }
                (
                    Component::Variant {
                        variant_name,
                        index,
                        arity,
                        ..
                    },
                    R::Variant(v, i, n),
                ) => variant_name == v && index == i && arity == n,
                _ => false,
            })
    };
    let dest = |to: &Destination| match to {
        Destination::Place(d) => place(d),
        Destination::Return => whole && pr.store == Some(PlaceId::local(RETURN_PLACE)),
        Destination::Call { argument, .. } => whole && pr.argument == Some(argument - 1),
        Destination::Invocation { .. } => whole && pr.argument == Some(0),
        _ => false,
    };
    // Aggregate constant operands have no source place or
    // producing call. The older census uses the operand type to
    // classify these as copyable. Do not assert a MIR Copy read.
    let constant = |slot: usize, read: Location| {
        t.how == "copy"
            && !t.alternative
            && pr.read == Some(read)
            && pr.operand == Some(slot)
            && pr.argument.is_none()
            && pr.source.is_none()
            && pr.producer.is_none()
            && pr.selected.is_none()
            && pr.selected_by.is_none()
            && pr.definitions.is_empty()
    };
    match p.fact() {
        Fact::Constant { dest, operand } => {
            t.how == "return"
                && t.returned
                && pr.read == Some(at)
                && pr.operand == Some(*operand)
                && pr.producer.is_none()
                && pr.source.is_none()
                && pr.selected.is_none()
                && pr.definitions.is_empty()
                && place(dest)
        }
        Fact::Result {
            dest,
            via: ResultPath::IntegerCast { source, .. },
            ..
        } => {
            t.how == "return"
                && t.returned
                && pr.read == p.delivery()
                && pr.source.as_ref() == Some(source)
                && pr.producer == Some(at)
                && pr.definitions == [at]
                && place(dest)
        }
        Fact::Store {
            dest,
            origin: Some(StoreOrigin::NamedConstant { .. }),
            ..
        } => {
            t.how == "constant"
                && pr.read == Some(at)
                && pr.operand.is_none()
                && pr.argument.is_none()
                && pr.producer.is_none()
                && pr.source.is_none()
                && pr.selected.is_none()
                && pr.definitions.is_empty()
                && place(dest)
        }
        Fact::Store {
            dest,
            origin:
                Some(StoreOrigin::StaticRead {
                    source, address, ..
                }),
            ..
        } => {
            t.how == "copy"
                && pr.read == Some(at)
                && pr.operand.is_none_or(|i| i == 0)
                && pr.argument.is_none()
                && pr.source.as_ref() == Some(source)
                && pr.selected.as_ref() == Some(source)
                && pr.producer.is_none()
                && pr.definitions.is_empty()
                && p.route() == [*address, at]
                && place(dest)
        }
        Fact::Store {
            dest,
            origin:
                Some(StoreOrigin::Member {
                    operand,
                    copy: true,
                    constant: true,
                    ..
                }),
            ..
        } => constant(*operand, at) && place(dest),
        Fact::Store {
            dest,
            origin:
                Some(StoreOrigin::Aggregate {
                    form,
                    arity,
                    constants: true,
                }),
            ..
        } => {
            use crate::facts::value_flow::ReturnPart;
            pr.store.as_ref() == Some(&dest.id)
                && match (form, &pr.destination_component[..]) {
                    (Construction::Array, [ReturnPart::Array(i)]) => i < arity && constant(*i, at),
                    (Construction::Variant { name, .. }, [ReturnPart::Variant(v, i, n)]) => {
                        i < arity && n == arity && v == name && constant(*i, at)
                    }
                    _ => false,
                }
        }
        Fact::Store {
            dest,
            origin: Some(StoreOrigin::Vector {
                list: Some(list), ..
            }),
            ..
        } if t.how == "copy" => {
            use crate::facts::value_flow::ReturnPart;
            pr.store.as_ref() == Some(&dest.id)
                && p.route() == [list.build, list.pass, at]
                && matches!(&pr.destination_component[..],[ReturnPart::Array(i)] if *i<list.arity && constant(*i,list.build))
        }
        Fact::Store {
            dest,
            origin: Some(StoreOrigin::Vector { .. } | StoreOrigin::Formatted { .. }),
            ..
        } => {
            t.how == "receipt"
                && pr.producer == Some(at)
                && pr.read.is_none()
                && pr.source.is_none()
                && pr.definitions.is_empty()
                && place(dest)
        }
        Fact::Yielded { dest, item, .. } => {
            let mode = match dest.ty {
                Category::SharedRef => "shared",
                Category::MutRef => "mut",
                _ => return false,
            };
            t.how == mode
                && place(dest)
                && pr.source.as_ref() == Some(item)
                && pr.read == Some(at)
                && pr.producer == p.route().first().copied()
                && pr.definitions == p.route()[..1]
        }
        Fact::Relay {
            argument, passed, ..
        } => {
            let Some((last, head)) = p.route().split_last() else {
                return false;
            };
            t.how == "argument"
                && whole
                && pr.producer == Some(at)
                && pr.read == Some(*last)
                && pr.source.as_ref() == Some(passed)
                && pr.argument == Some(argument - 1)
                && pr.definitions.iter().eq(head.iter().rev())
        }
        Fact::Result {
            dest,
            via: ResultPath::Selection(s),
            ..
        } if t.how == "copy" && !s.reborrow => {
            pr.producer == Some(s.call)
                && pr.read == Some(s.store)
                && pr.source.as_ref() == Some(&s.selected)
                && pr.operand.is_none_or(|i| i == 0)
                && pr.definitions == [s.call]
                && place(dest)
        }
        Fact::Result {
            via:
                ResultPath::ForFormatting {
                    formatting: f,
                    loan,
                },
            dest,
            ..
        } => {
            let [call, issue, packed, reborrow, builder] = p.route() else {
                return false;
            };
            t.how == "argument"
                && whole
                && *call == at
                && pr.argument == Some(0)
                && pr.read == Some(f.builder)
                && pr.producer.is_none()
                && pr.source.as_ref() == Some(&f.passed)
                && loan.source == *dest
                && (*packed, *reborrow, *builder) == (f.packed, f.reborrow, f.builder)
                && pr.definitions == [f.reborrow, f.packed, *issue]
        }
        Fact::Result { dest, .. } => {
            pr.producer == Some(at)
                && place(dest)
                && (t.how == "receipt" || t.how == "return" && dest.id.local == RETURN_PLACE)
        }
        Fact::Borrow {
            loan,
            usage:
                Some(BorrowUse::Assertion {
                    packed,
                    unpacked,
                    read,
                    comparison,
                    operand,
                    reborrow: true,
                    ..
                }),
            ..
        } => {
            // Match the comparison, never the branch-local failure
            // handler. Do not also score the same read as an argument.
            t.how == "shared"
                && whole
                && pr.argument == Some(*operand)
                && pr.read == Some(at)
                && pr.source.as_ref() == Some(&loan.source.id)
                && pr.producer.is_none()
                && pr.definitions.is_empty()
                && p.route() == [at, *packed, *unpacked, *read, *comparison]
        }
        Fact::Borrow {
            usage: Some(BorrowUse::Argument { passed, .. }),
            to: Some(Destination::Call { argument, .. }),
            ..
        } => {
            let [issue, via, call] = p.route() else {
                return false;
            };
            t.how == "argument"
                && whole
                && pr.argument == Some(argument - 1)
                && pr.read == Some(*call)
                && pr.source.as_ref() == Some(passed)
                && pr.definitions == [*via, *issue]
                && pr.producer.is_none()
        }
        Fact::Borrow {
            usage: Some(BorrowUse::Loop { passed, into }),
            ..
        } => {
            t.how == "argument"
                && whole
                && pr.argument == Some(0)
                && pr.read == Some(*into)
                && pr.source.as_ref() == Some(passed)
                && pr.definitions == [at]
                && pr.producer.is_none()
        }
        Fact::Borrow {
            usage: Some(BorrowUse::Return { via, .. }),
            ..
        } => {
            t.how == "return"
                && whole
                && pr.source.as_ref() == Some(via)
                && pr.read == pr.final_at
                && pr.store == Some(PlaceId::local(RETURN_PLACE))
                && pr.producer.is_none()
                && pr.definitions.is_empty()
        }
        Fact::Borrow {
            formatting: Some(f),
            ..
        } if t.how == "argument" => {
            // This row describes the formatter builder's operand,
            // not the issue instruction. Match every definition back
            // to the original borrow, including the tuple slot.
            whole
                && pr.argument == Some(0)
                && pr.read == Some(f.builder)
                && pr.source.as_ref() == Some(&f.passed)
                && pr.definitions == [f.reborrow, f.packed, at]
                && p.route() == [at, f.packed, f.reborrow, f.builder]
        }
        Fact::Move {
            source,
            to,
            operand,
        }
        | Fact::Copy {
            source,
            to,
            operand,
        } => {
            let mode = if matches!(p.fact(), Fact::Move { .. }) {
                "move"
            } else {
                "copy"
            };
            pr.source.as_ref() == Some(&source.id)
                && pr.read == Some(at)
                && pr.operand.is_none_or(|i| i == *operand)
                && dest(to)
                && (t.how == mode || (t.how == "return" && *to == Destination::Return))
        }
        Fact::Borrow { loan, to, .. } => {
            let mode = match loan.kind {
                LoanKind::Shared => "shared",
                LoanKind::Mutable => "mut",
            };
            (t.how == mode || t.how == "return" && *to == Some(Destination::Return))
                && pr.read == Some(at)
                && pr.source.as_ref() == Some(&loan.source.id)
                && match to {
                    Some(target) => dest(target),
                    None => loan.receiver.as_ref().is_some_and(place),
                }
        }
        _ => false,
    }
}

pub(super) fn required(log: &svg::Audit, contract: &Value, bodies: &[SingleBody]) -> Value {
    let Some(rows) = contract["census"].as_array() else {
        return Value::Null;
    };
    let mut issues = BTreeMap::new();
    for c in rows {
        if c["effect"]["role"] != "Borrow" {
            continue;
        }
        let Some((b, _)) = c["stmt"].as_str().and_then(|s| s.split_once('#')) else {
            continue;
        };
        let Some(k) = c["effect"]["slot"]["Loan"]["loan"].as_u64() else {
            continue;
        };
        let at = &c["effect"]["occurrence"]["at"];
        if let Ok(b) = b.parse() {
            issues.insert((b, k), format!("bb{}[{}]", at[0], at[1]));
        }
    }
    let mut used = BTreeSet::new();
    let mut out = vec![];
    let mut index = BTreeMap::<_, Vec<_>>::new();
    let mut result_arrows = BTreeMap::new();
    for (i, p) in log.printed.iter().enumerate() {
        if let (MarkRef::Arrow(a), Fact::Result { .. }) = (&p.domain().mark, p.fact()) {
            result_arrows.insert((u64::from(p.domain().body.def_index()), u64::from(a.0)), i);
        }
        let d = p.domain();
        if let Fact::CallerBoundary {
            boundary: Boundary::ThroughTry(f),
            ..
        } = p.fact()
        {
            index
                .entry((
                    u64::from(f.end.block.as_u32()),
                    f.end.statement_index as u64,
                ))
                .or_default()
                .push((i, 1, MarkWitness::Edge(f.end, f.after)));
        }
        if let Some(second) = reborrow(p) {
            let at = second.at;
            index
                .entry((u64::from(at.block.as_u32()), at.statement_index as u64))
                .or_default()
                .push((i, 1, MarkWitness::Point(Cut::At(at))));
        }
        for (j, w) in members(&d.witness)
            .iter()
            .filter(|w| matches!(w, MarkWitness::Point(_) | MarkWitness::Edge(..)))
            .cloned()
            .chain(inputs(p))
            .enumerate()
        {
            let at = match w {
                MarkWitness::Point(c) => c.at(),
                MarkWitness::Edge(a, _) => a,
                _ => continue,
            };
            index
                .entry((at.block.as_u32() as u64, at.statement_index as u64))
                .or_default()
                .push((i, j, w));
        }
    }
    for c in rows {
        match c["rule"].as_str() {
            Some("CENSUS.TRANSFER" | "CENSUS.RESULT") => {}
            Some("CENSUS.DROP") if !c["required"].is_null() => {}
            _ => continue,
        }
        let at = &c["effect"]["occurrence"]["at"];
        let key = if c["argument"].is_null() {
            at[0].as_u64().zip(at[1].as_u64())
        } else {
            Some((0, 0))
        };
        let arrow = &c["result_arrow"];
        let projected = arrow[0]
            .as_u64()
            .zip(arrow[1].as_u64())
            .and_then(|key| result_arrows.get(&key))
            .map(|&i| (i, 0))
            .filter(|id| c["rule"] == "CENSUS.RESULT" && !used.contains(id));
        let id = key
            .and_then(|k| index.get(&k))
            .into_iter()
            .flatten()
            .find_map(|(i,j,w)| {
                let p=&log.printed[*i];
                let second=matches!(p.fact(),Fact::End{secondary:Some(s),..} if
                    c["effect"]["role"]=="BorrowEnd" && c["effect"]["slot"]["Loan"]["loan"]==json!(s.slot));
                let member=if second{1}else if *j<members(&p.domain().witness).len(){*j}else{
                    match p.fact(){
                        Fact::Result{..} if c["rule"]=="CENSUS.RESULT" && c["disposition"]=="not_drawn:call_to_call"
                            && arrow.is_null()=>*j,
                        Fact::Borrow{..} if c["effect"]["role"]=="Borrow" && reborrow(p).is_some()=>1,
                        Fact::CallerBoundary{boundary:Boundary::ThroughTry(_),..} if c["effect"]["role"]=="BorrowEnd"=>
                            1+usize::from(c["effect"]["slot"]["Loan"]["origin"]=="borrowck"),
                        _=>return None,
                    }
                };
                (!used.contains(&(*i,member)) && matches_effect(c,p,w,&issues)).then_some((*i,member))
            }).or(projected);
        if let Some(i) = id {
            used.insert(i);
        }
        let member = id.map(|(_, j)| j);
        let id = id.map(|(i, _)| i);
        out.push(json!({"result_arrow":arrow,"member":member,"rule":c["rule"],"stmt":c["stmt"],"role":if c["rule"]=="CENSUS.RESULT"{json!("Result")}else if c["argument"].is_null(){c["effect"]["role"].clone()}else{json!("Parameter")},
            "source_only":id.is_some_and(|i|matches!(log.printed[i].fact(),Fact::Move{to:Destination::Unspecified,..}|Fact::Copy{to:Destination::Unspecified,..})),
            "roles":c["roles"],"disposition":c["disposition"],"proof":id}));
    }
    let mut used = BTreeSet::new();
    let ids: BTreeMap<_, _> = bodies
        .iter()
        .map(|b| (b.function.body.index.as_u32(), b))
        .collect();
    let mut deliveries = BTreeMap::<_, Vec<usize>>::new();
    for (i, p) in log.printed.iter().enumerate() {
        if let Some(at) = p.delivery() {
            deliveries
                .entry((p.domain().body.def_index(), at))
                .or_default()
                .push(i);
        }
    }
    for row in rows.iter().filter(|r| r["rule"] == "CENSUS.STORE") {
        let stmt = &row["stmts"][0];
        let t = stmt.as_str().and_then(|token| {
            let (b, i) = token.split_once("#transport:")?;
            let b = b.parse::<u32>().ok()?;
            Some((
                b,
                ids.get(&b)?.model.transfers.get(i.parse::<usize>().ok()?)?,
            ))
        });
        let proof = t.and_then(|(body, t)| {
            let key = (body, t.proof.final_at?);
            deliveries.get(&key)?.iter().find_map(|&i| {
                let p = &log.printed[i];
                // Each slot in an exhaustive product statement is
                // independently checked by delivered, at most once.
                let member = if t.how == "copy"
                    && matches!(
                        p.fact(),
                        Fact::Store {
                            origin: Some(
                                StoreOrigin::Aggregate {
                                    constants: true,
                                    ..
                                } | StoreOrigin::Vector { list: Some(_), .. }
                            ),
                            ..
                        }
                    ) {
                    Some(t.proof.operand?)
                } else {
                    None
                };
                (!used.contains(&(i, member))
                    && p.domain().body.def_index() == body
                    && delivered(t, p))
                .then_some((i, member))
            })
        });
        if let Some(id) = proof {
            used.insert(id);
        }
        out.push(
            json!({"rule":"CENSUS.STORE","role":"Transport","stmt":stmt,"mode":t.map(|(_,v)|v.how),"transport":t.map(|(_,v)|v),
            "proof":proof.map(|p|p.0),"operand_member":proof.and_then(|p|p.1),"disposition":row["disposition"]}),
        );
    }
    Value::Array(out)
}

// Overlapping program cohorts for reporting only. These are compiler
// constructs, never guards for the assertions themselves.
pub(super) fn cohorts(tcx: TyCtxt<'_>, facts: &CrateFacts) -> BTreeSet<&'static str> {
    use rustc_hir::{
        intravisit::{self, Visitor},
        Expr, ExprKind, LetStmt, MatchSource,
    };
    use rustc_middle::{mir::TerminatorKind, ty};
    #[derive(Default)]
    struct Tags(BTreeSet<&'static str>);
    impl<'v> Visitor<'v> for Tags {
        fn visit_expr(&mut self, e: &'v Expr<'v>) {
            match e.kind {
                ExprKind::Closure(..) => {
                    self.0.insert("closures");
                }
                ExprKind::Match(_, _, MatchSource::ForLoopDesugar) => {
                    self.0.insert("for or iterator");
                }
                ExprKind::Match(_, _, MatchSource::TryDesugar(..)) => {
                    self.0.insert("? or let else");
                }
                ExprKind::Match(_, _, MatchSource::FormatArgs) => {
                    self.0.insert("formatting");
                }
                _ => {}
            }
            intravisit::walk_expr(self, e);
        }
        fn visit_local(&mut self, l: &'v LetStmt<'v>) {
            if l.els.is_some() {
                self.0.insert("? or let else");
            }
            intravisit::walk_local(self, l);
        }
    }
    let mut tags = Tags::default();
    for f in &facts.bodies {
        let id = f.def_id.expect_local();
        tags.visit_expr(tcx.hir_body_owned_by(id).value);
        if !f.iterators.is_empty() {
            tags.0.insert("for or iterator");
        }
        if f.loans.iter().any(|l| l.two_phase) {
            tags.0.insert("two-phase");
        }
        let body = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
        for ev in f.rows.iter().flat_map(|r| &r.facts) {
            if matches!(ev.fact, crate::facts::Fact::Move { .. })
                && ev.place.as_ref().is_some_and(|p| !p.projection.is_empty())
            {
                let bb = ev.occurrence.at.block;
                let mut work = vec![bb];
                let mut seen = BTreeSet::new();
                while let Some(b) = work.pop() {
                    if !seen.insert(b) {
                        continue;
                    }
                    for next in body[b]
                        .terminator()
                        .successors()
                        .filter(|&n| !body[n].is_cleanup)
                    {
                        if next == bb {
                            tags.0.insert("projected move in loop");
                        }
                        work.push(next);
                    }
                }
            }
        }
        for block in body.basic_blocks.iter() {
            let TerminatorKind::Call { func, .. } = &block.terminator().kind else {
                continue;
            };
            let span = block.terminator().source_info.span;
            if span
                .macro_backtrace()
                .filter_map(|e| e.macro_def_id)
                .any(|id| {
                    [
                        "print_macro",
                        "println_macro",
                        "eprint_macro",
                        "eprintln_macro",
                        "format_macro",
                    ]
                    .iter()
                    .any(|n| tcx.is_diagnostic_item(rustc_span::Symbol::intern(n), id))
                })
            {
                tags.0.insert("formatting");
            }
            if span.from_expansion() {
                continue;
            }
            let Some((callee, _)) = func.const_fn_def() else {
                continue;
            };
            if callee.is_local() {
                continue;
            }
            let sig = tcx
                .fn_sig(callee)
                .instantiate_identity()
                .skip_norm_wip()
                .skip_binder();
            for arg in sig.inputs() {
                if let ty::Ref(region, ..) = arg.kind() {
                    if !region.is_static()
                        && !region.is_erased()
                        && sig.output().walk().any(|a| a.as_region() == Some(*region))
                    {
                        tags.0.insert("library lifetime ties");
                    }
                }
            }
        }
    }
    if tags.0.is_empty() {
        tags.0.insert("other");
    }
    tags.0
}
