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
    if let Fact::Parameter {
        dest,
        part: None,
        wild,
    } = p.fact()
    {
        if *wild && c["argument"].is_null() {
            return c["stmt"] == format!("{b}#wild:{}", dest.id.local.as_u32())
                && c["effect"].is_null()
                && c["argument"].is_null()
                && dest.id.projection.is_empty()
                && *witness
                    == MarkWitness::Point(Cut::Before(
                        rustc_middle::mir::START_BLOCK.start_location(),
                    ));
        }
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
    if let Fact::Drop {
        exit,
        decision,
        leg,
        ..
    } = p.fact()
    {
        let entry = match decision {
            DropDecision::Unwind { cleanup,.. }
            | DropDecision::Runtime {
                cleanup: Some(cleanup),
                ..
            } if leg.is_none() => Some(cleanup.entry),
            _ => *leg,
        };
        if occ["exit"] != json!(exit) || occ["successor"] != json!(entry) {
            return false;
        }
    } else if let Fact::End {
        link: Some(EndLink::Departure { exit }),
        ..
    }
    | Fact::CallerBoundary {
        boundary: Boundary::UnusedReturn { exit } | Boundary::CleanupRead { exit, .. },
        ..
    } = p.fact()
    {
        if json!(exit) != occ["exit"]
            || p.route().first().copied().map(xy) != Some(occ["exit"].clone())
            || p.route().last() != Some(&at)
        {
            return false;
        }
    } else if !occ["exit"].is_null() {
        return false;
    }
    // An unused co-holder is an additional obligation, distinct
    // from the release even when they have identical effect tokens.
    if let Fact::End {
        link: Some(EndLink::Unused { holder, .. }),
        ..
    } = p.fact()
    {
        if c["why"] != "unused co-holder" || c["from"] != holder.name || c["var"] != holder.name {
            return false;
        }
    } else if c["why"] == "unused co-holder" {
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
        (Some("Drop"), Fact::CheckedUse{place,cleanup:None,..}) =>
            occ["successor"].is_null() && occ["exit"].is_null() && slot["Place"]==json!(place.id) &&
            c["disposition"]=="checked_drop_use",
        (Some("Drop"), Fact::NoPayload { subject, checked: true, .. }) =>
            occ["successor"].is_null() && occ["exit"].is_null() && slot["Place"] == json!(subject),
        (
            Some("Init"),
            Fact::Parameter {
                dest,
                part: Some(_),
                ..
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
        (Some("Move"),Fact::Consumed{source,..}) => {
            slot["Place"]==json!(source.id) && matches!(*witness,MarkWitness::Point(Cut::At(_)))
                && occ["successor"].is_null() && occ["exit"].is_null()
        }
        (Some("BorrowEnd"), Fact::CallerBoundary { slot: k, .. }) => {
            slot["Loan"]["origin"] == "caller"
                && slot["Loan"]["loan"] == json!(k)
                && match *witness {
                    MarkWitness::Edge(_, z) => xy(z) == occ["successor"],
                    MarkWitness::Point(Cut::At(_) | Cut::Before(_)) => occ["successor"].is_null(),
                    _ => false,
                }
        }
        (Some("Borrow"), Fact::Handoff { delivery:d }) => {
            let Some(Parcel::YieldLoan{index:Some(index),..})=d.parcel else{return false};
            let ItemOrigin::Projection{part,producer,..}=&d.origin else{return false};
            at==d.read && p.route()==[*producer,at] && d.input.as_ref()==Some(&part.id)
                && slot["Loan"]["origin"]=="borrowck" && slot["Loan"]["loan"]==json!(index)
                && issues.get(&(p.domain().body.def_index(),index as u64))==Some(&format!("{at:?}"))
                && occ["successor"].is_null()
        }
        (Some("Borrow"), Fact::Reserve { loan, .. } | Fact::Borrow { loan, .. })
        | (Some("BorrowEnd"), Fact::End { loan, .. } | Fact::Duration { loan, .. }) => {
            if matches!(p.fact(), Fact::End { .. } | Fact::Duration { .. })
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
pub(super) fn delivered(
    t: &crate::facts::draw_model::transfers::Transfer,
    p: &verify::Proven,
) -> bool {
    use rustc_middle::mir::RETURN_PLACE;
    let pr = &t.proof;
    // A return directly from a selected arm has an exact proof on
    // its own read. A joined store with multiple definitions needs
    // separate evidence for which definition reached it.
    // A call returning into a temporary which then becomes a
    // component of an alternative return has *two* relevant cuts.
    // Bind the producer and its sole consumer, including the arm.
    if let Fact::Consumed{expansion_input:Some(delivery),macro_name:Some(mac),..}=p.fact(){
        return t.destination==format!("{mac}!") && check_delivery(t,p,delivery)
    }
    if let Fact::Handoff { delivery } = p.fact() {
        return check_delivery(t, p, delivery);
    }
    // A static initialized directly by a call already has the
    // complete receipt. Reconstruct the exact handoff, including the
    // normal edge, so a second sentence need not repeat the first.
    if let Fact::StaticInit { dest, value:InitialContents::Produced{callee}, .. } = p.fact() {
        let &[Cut::OnEdge(producer,normal)] = p.context() else { return false };
        if p.route() != [producer] || dest.id != PlaceId::local(RETURN_PLACE)
            || p.domain().witness != MarkWitness::Point(Cut::AfterNormal(producer))
            || !dest.components.is_empty() || t.alternative || t.staged || t.source_side {
            return false;
        }
        return check_delivery(t, p, &Delivery {
            origin: ItemOrigin::Call{callee:callee.clone(),slot:dest.id.clone(),producer,normal},
            mode: Pass::ByValue,
            destination: Recipient::Binding{root:dest.id.clone(),dest:dest.clone()},
            read:producer, receipt:true, source_side:false,
            components:vec![], definitions:vec![], selection:vec![],
            selector:None, reborrow:None, parcel:None, binding_read:None,
            operand:None, input:None, or_pattern:None, same_arm:false, extracted:false,
        });
    }
    // A direct, selected move or copy is already stated on its
    // arrow. Reconstruct the same certificate from that fact instead
    // of adding a second source mark. It cannot cover a receipt.
    if t.source_side && t.alternative && p.route().len() == 1 && p.cue().is_some() {
        let direct = match p.fact() {
            Fact::Move {
                source,
                to: Destination::Place(dest),
                operand,
            } => Some((source, dest, *operand, Pass::Move)),
            Fact::Copy {
                source,
                to: Destination::Place(dest),
                operand,
            } => Some((source, dest, *operand, Pass::Copy)),
            _ => None,
        };
        if let Some((source, dest, i, mode)) = direct {
            if dest.components.is_empty()
                && check_delivery(
                    t,
                    p,
                    &Delivery {
                        or_pattern: None,
                        reborrow: None,
                        binding_read: None,
                        same_arm: false,
                        origin: ItemOrigin::Binding {
                            place: source.clone(),
                            mode,
                        },
                        mode,
                        destination: Recipient::Binding {
                            root: dest.id.clone(),
                            dest: dest.clone(),
                        },
                        selector: None,
                        parcel: None,
                        extracted: false,
                        selection: vec![],
                        components: vec![],
                        definitions: vec![],
                        source_side: true,
                        read: p.route()[0],
                        receipt: false,
                        operand: Some(i),
                        input: Some(source.id.clone()),
                    },
                )
            {
                return true;
            }
        }
    }
    let staged_arm = matches!(
        p.fact(),
        Fact::Result {
            via: ResultPath::Staged { .. },
            ..
        }
    ) && t.returned
        && t.how == "return"
        && t.alternative
        && !t.pattern_alternative
        && p.arm().is_some()
        && p.cue().is_some()
        && pr.selected_by.is_none();
    let branch_output = matches!(p.fact(), Fact::Output { .. })
        && t.returned
        && t.how == "return"
        && t.alternative
        && !t.pattern_alternative
        && p.arm().is_some()
        && p.cue().is_some()
        && pr.selected_by.is_none();
    if t.alternative && !staged_arm && !branch_output {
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
        Fact::Store {
            dest,
            origin:
                Some(StoreOrigin::Element {
                    read,
                    operand,
                    literal: true,
                    ..
                }),
            ..
        } => {
            !t.source_side
                && !t.returned
                && constant(*operand, *read)
                && p.route().contains(read)
                && place(dest)
        }
        Fact::Store {
            dest,
            stored: Some(s),
            origin,
            ..
        } => {
            // The store is a different operation from delivery on
            // the arrow. Require the value read by *this* installation.
            if t.source_side
                || t.staged
                || t.returned
                || t.alternative
                || pr.selected_by.is_some()
                || pr.argument.is_some()
                || !place(dest)
                || pr.read != Some(s.read)
                || !(at == s.read
                    || matches!(origin,Some(StoreOrigin::Element{read,..}) if *read==s.read && p.route().contains(read)))
                || pr.operand != s.operand
                || pr.source.as_ref() != Some(&s.input)
                || pr.definitions != s.definitions
                || pr.selected.as_ref().is_some_and(|q| match &s.source {
                    Supply::Payload { selected, .. } => q != selected,
                    _ => q != &s.input,
                })
            {
                return false;
            }
            let producer = match &s.source {
                Supply::Produced { at, .. } => Some(*at),
                Supply::Selection(proof) => Some(proof.call),
                Supply::Payload { call, .. } => Some(*call),
                _ => None,
            };
            let mode = match (&s.source, &s.mode) {
                (Supply::Payload { iterator: true, .. }, _) if dest.ty == Category::SharedRef => {
                    "shared"
                }
                (Supply::Payload { iterator: true, .. }, _) if dest.ty == Category::MutRef => "mut",
                (_, Pass::Copy | Pass::ByValue) => "copy",
                (_, Pass::Move) => "move",
            };
            t.how == mode && pr.producer == producer
        }
        Fact::MacroInput {
            loan,
            passed,
            purpose,
            arg,
            ..
        } => {
            let Some((&call, stages)) = p.route().split_last() else {
                return false;
            };
            let Some(issue) = stages.first() else {
                return false;
            };
            if !whole
                || t.alternative
                || pr.store.is_some()
                || pr.producer.is_some()
                || pr.argument != Some(*arg)
                || pr.selected_by.is_some()
                || call != at
                || format!("{issue:?}") != loan.issue
            {
                return false;
            }
            if *purpose == MacroUse::Failure {
                t.how == "shared"
                    && pr.read == Some(*issue)
                    && pr.source.as_ref() == Some(&loan.source.id)
                    && pr.selected == pr.source
                    && pr.definitions.is_empty()
                    && pr.operand == Some(0)
            } else {
                t.how == "argument"
                    && pr.read == Some(at)
                    && pr.source.as_ref() == Some(passed)
                    && pr.operand.is_none()
                    && pr.selected.is_none()
                    && pr.definitions.iter().eq(stages.iter().rev())
            }
        }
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
        Fact::Output {
            source,
            dest,
            slot,
            operation,
            steps,
            ..
        } => {
            t.how == "return"
                && t.returned
                && !t.source_side
                && pr.read == Some(at)
                && pr.operand == *slot
                && pr.argument.is_none()
                && pr.selected_by.is_none()
                && pr.producer.is_none()
                && pr.source.as_ref() == Some(&source.id)
                && pr.selected.as_ref() == operation.is_none().then_some(&source.id)
                && pr.definitions == *steps
                && dest.id.local == RETURN_PLACE
                && place(dest)
        }
        Fact::StaticCopy {
            dest,
            source,
            address,
            ..
        } => {
            t.source_side
                && !t.alternative
                && t.how == "copy"
                && pr.read == Some(at)
                && pr.operand == Some(0)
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
                Some(StoreOrigin::StaticRead {
                    source, address, ..
                }),
            ..
        } => {
            !t.source_side
                && t.how == "copy"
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
                    copy_type: true,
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
                    ..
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
            via:
                ResultPath::Staged {
                    operand,
                    source,
                    field,
                    ..
                },
            ..
        } if staged_arm => {
            field.is_none()
                && pr.producer == Some(at)
                && pr.definitions == [at]
                && pr.source.as_ref() == Some(source)
                && pr.selected == pr.source
                && pr.read == pr.final_at
                && pr.argument.is_none()
                && pr.operand == Some(*operand)
                && p.route().len() == 2
                && p.route()[0] == at
                && dest.id.local == RETURN_PLACE
                && place(dest)
        }
        Fact::Result {
            dest,
            via:
                ResultPath::Staged {
                    source,
                    field: Some(c),
                    ..
                },
            ..
        } if !whole => {
            use crate::facts::value_flow::ReturnPart as R;
            !t.alternative
                && t.staged
                && t.how == "receipt"
                && dest.components.is_empty()
                && pr.producer == Some(at)
                && pr.store.as_ref() == Some(&dest.id)
                && pr.read.is_none()
                && pr.source.is_none()
                && pr.selected.as_ref() == Some(source)
                && pr.definitions.is_empty()
                && pr.selected_by.is_none()
                && pr.operand.is_none()
                && pr.argument.is_none()
                && p.route().len() == 2
                && p.route()[0] == at
                && match (c, pr.destination_component.as_slice()) {
                    (Component::Tuple(i), [R::Tuple(j)]) => i == j,
                    (Component::Field { index, field, adt }, [R::Field(i, t, f)]) => {
                        index == i && adt == t && field == f
                    }
                    _ => false,
                }
        }
        Fact::Result {
            dest,
            via: ResultPath::Selection(s),
            ..
        } if s.reborrow && t.returned => {
            t.how == "return"
                && dest.id.local == RETURN_PLACE
                && place(dest)
                && pr.producer.is_none()
                && pr.read == Some(s.store)
                && pr.argument.is_none()
                && pr.operand.is_none()
                && pr.source.as_ref() == Some(&s.final_input)
                && pr.selected.is_none()
                && pr.selected_by.is_none()
                && pr.definitions.is_empty()
                && at == s.call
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
        Fact::Result {
            via: ResultPath::Portion { .. },
            ..
        } => false,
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
                LoanKind::Unique => return false,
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

pub(super) fn required(
    tcx: TyCtxt<'_>,
    log: &svg::Audit,
    contract: &Value,
    bodies: &[SingleBody],
) -> Value {
    let Some(rows) = contract["census"].as_array() else {
        return Value::Null;
    };
    let classes = classify::Classes::collect(tcx, bodies);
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
    for &(body, at, local) in &classes.consumed {
        let proof=log.printed.iter().enumerate().position(|(i,p)| {
            p.domain().body.def_index()==body && p.domain().witness==MarkWitness::Point(Cut::At(at)) &&
            matches!(p.fact(),Fact::Consumed{source,..} if source.id==PlaceId::local(local)) &&
            log.records[i]["role"]=="dot"
        });
        out.push(json!({"rule":"CENSUS.CONSUMED","role":"Consumed","stmt":format!("{body}#consumed:{at:?}:{local:?}"),
            "disposition":"required:consumed","c5":classes.consumed_skip(body,at,local),"proof":proof,"effect":{"role":"Consumed","slot":{"Place":PlaceId::local(local)},
            "occurrence":{"at":[at.block.as_u32(),at.statement_index]}}}));
    }
    let mut index = BTreeMap::<_, Vec<_>>::new();
    let mut result_arrows = BTreeMap::new();
    let ids: BTreeMap<_, _> = bodies
        .iter()
        .map(|b| (b.function.body.index.as_u32(), b))
        .collect();
    for (i, p) in log.printed.iter().enumerate() {
        if let Fact::Result {
            via:
                ResultPath::Portion {
                    arrow,
                    call,
                    source,
                    ..
                },
            ..
        } = p.fact()
        {
            let body = p.domain().body.def_index();
            let matches = ids
                .get(&body)
                .and_then(|b| b.model.arrow_records.get(*arrow as usize))
                .is_some_and(|r| {
                    r.body.def_index() == body
                        && r.effect.is_none()
                        && r.call_result
                            .as_ref()
                            .is_some_and(|org| org.at == *call && org.place == source.id)
                        && r.at.is_some_and(|at| {
                            p.domain().witness == MarkWitness::Point(Cut::At(at))
                                && matches!(&p.domain().mark,MarkRef::Operand(x) if *x==at)
                                || p.domain().witness == MarkWitness::Point(Cut::At(at))
                                    && matches!(&p.domain().mark,MarkRef::Arrow(a) if a.0==*arrow)
                        })
                });
            if matches {
                result_arrows.insert((u64::from(body), u64::from(*arrow)), i);
            }
        } else if let (MarkRef::Arrow(a), Fact::Result { .. }) = (&p.domain().mark, p.fact()) {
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
    let mut hidden = BTreeSet::new();
    for c in rows {
        match c["rule"].as_str() {
            Some("CENSUS.TRANSFER" | "CENSUS.RESULT") => {}
            Some("CENSUS.DROP") if !c["required"].is_null() || c["disposition"]=="checked_drop_use" => {}
            _ => continue,
        }
        let at = &c["effect"]["occurrence"]["at"];
        let key = if c["argument"].is_null()
            && !c["stmt"].as_str().is_some_and(|s| s.contains("#wild:"))
        {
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
        let role = classes.role(c);
        // The contract can replace a folded transport with an
        // unplaced try read. Recover its original *typed* identity
        // only when the transfer ledger and the independent delivery
        // proof on a concrete return agree on the full effect.
        let recovery = if c["stmt"].is_null() {
            restored_read(c, log, &ids)
        } else {
            None
        };
        let original;
        let checked = if let Some(tag) = &recovery {
            original = {
                let mut row = c.clone();
                row["stmt"] = json!(tag);
                row
            };
            &original
        } else {
            c
        };
        let id = key
            .and_then(|k| index.get(&k))
            .into_iter()
            .flatten()
            .find_map(|(i,j,w)| {
                let p=&log.printed[*i];
                // A note about eventual destruction on a constructor
                // receipt is useful, but it cannot discharge the actual
                // poll body's drop. The binding now has a visible column.
                if matches!(p.fact(),Fact::Drop{decision:DropDecision::Inside{future:Some(_),..},..}){return None}
                if let Fact::Relay{mode:RelayMode::Compared{consumer,selected,..}|
                    RelayMode::Tested{consumer,selected,..}|RelayMode::Invoked{consumer,selected,..},..}=p.fact(){
                    // Multiple consumers can share the same Init token.
                    // Bind each read back to its own selected result
                    // place, call cut and physical input occurrence.
                    let MarkWitness::Edge(call,_)=*w else{return None};
                    let at=p.delivery()?;
                    let b=ids.get(&p.domain().body.def_index())?;
                    if *consumer!=format!("{at:?}") || p.route().first()!=Some(&call) ||
                        !b.model.arrow_records.iter().any(|r|r.body==b.model.body_id && r.consumer==Some(at) &&
                            r.call_result.as_ref().is_some_and(|q|q.at==call && q.place==*selected) &&
                            r.effect.as_ref().is_some_and(|e|e.body==r.body && e.occurrence.at==call &&
                                matches!(e.slot,crate::facts::effects::EffectSlot::Result))){
                        return None
                    }
                }
                if c["effect"]["role"]=="Borrow" && (role=="Reservation")!=matches!(p.fact(),Fact::Reserve{..}){return None}
                let second=matches!(p.fact(),Fact::End{secondary:Some(s),..} if
                    c["effect"]["role"]=="BorrowEnd" && c["effect"]["slot"]["Loan"]["loan"]==json!(s.slot));
                // Wildcards have two independent claims. Entry supplies
                // the numbered argument. Its HIR pattern binds no name.
                let member=if role=="WildcardParameter" && matches!(p.fact(),Fact::Parameter{wild:true,..}){1}
                    else if second{1}else if *j<members(&p.domain().witness).len(){*j}else{
                    match p.fact(){
                        Fact::Result{..} if c["rule"]=="CENSUS.RESULT" && c["disposition"]=="not_drawn:call_to_call"
                            && arrow.is_null()=>*j,
                        Fact::Borrow{..} if c["effect"]["role"]=="Borrow" && reborrow(p).is_some()=>1,
                        Fact::CallerBoundary{boundary:Boundary::ThroughTry(_),..} if c["effect"]["role"]=="BorrowEnd"=>
                            1+usize::from(c["effect"]["slot"]["Loan"]["origin"]=="borrowck"),
                        _=>return None,
                    }
                };
                (!used.contains(&(*i,member)) && matches_effect(checked,p,w,&issues)).then_some((*i,member))
            }).or(projected);
        if let Some(i) = id {
            used.insert(i);
        }
        let member = id.map(|(_, j)| j);
        let id = id.map(|(i, _)| i);
        let c6 = classes.c6(c);
        // Audit hidden cleanup with the same occurrence check as a
        // printed effect. A separate namespace prevents it from
        // satisfying a normal-path obligation.
        let internal = c6.as_ref().and_then(|_| log.cleanup.iter().find_map(|(n,p)| {
            (!hidden.contains(n) && matches_effect(checked,p,&p.domain().witness,&issues)).then_some(*n)
        }));
        if let Some(n) = internal { hidden.insert(n); }
        out.push(json!({"resolved_site":classes.origin(c).map(|(body,at)|(body,at.block.as_u32(),at.statement_index)),
            "restored_read":recovery,"result_arrow":arrow,"member":member,"rule":c["rule"],"stmt":c["stmt"],"role":role,"effect":c["effect"],"c1":classes.c1(c),"c5":classes.c5(c),"c6":c6,"internal_cleanup":internal,"c8":classes.c8(c,&issues),
            "source_only":id.is_some_and(|i|matches!(log.printed[i].fact(),Fact::Move{to:Destination::Unspecified,..}|Fact::Copy{to:Destination::Unspecified,..})),
            "roles":c["roles"],"disposition":c["disposition"],"proof":id}));
    }
    let mut used = BTreeSet::new();

    // Success reads and argument arrivals have separate statement
    // identities even when both records belong to one drawn arrow.
    let mut successes = BTreeMap::new();
    for (i, p) in log.printed.iter().enumerate() {
        if let Some(token) = success_stmt(p, &ids) {
            successes.insert(token, i);
        }
    }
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
        let proof = proof.or_else(|| {
            let i = *successes.get(stmt.as_str()?)?;
            (!used.contains(&(i, None))).then_some((i, None))
        });
        if let Some(id) = proof {
            used.insert(id);
        }
        out.push(
            json!({"rule":"CENSUS.STORE","role":"Transport","stmt":stmt,"mode":t.map(|(_,v)|v.how),"transport":t.map(|(_,v)|v),"c1":t.and_then(|(b,v)|classes.report_leg(b,v)),"c5":t.and_then(|(b,v)|classes.hidden_transfer(b,v)),
            "proof":proof.map(|p|p.0),"operand_member":proof.and_then(|p|p.1),"disposition":row["disposition"]}),
        );
    }
    // Placement in the original timeline is not a verdict. Resolve
    // *every* collected effect, including those with no arrow or V1
    // text target. A proof has priority. Retain the independent rule
    // for the visibility audit, which may reject a proposed mark.
    for row in &mut out {
        let placement = row["disposition"].take();
        let rule = if !row["c6"].is_null() {
            Some("C6")
        } else if !row["c1"].is_null() {
            Some("C1")
        } else if placement == "exempt:not_runtime" {
            Some("C4")
        } else if placement == "exempt:operator" && row["role"] == "Copy" {
            Some("C2")
        } else if placement == "exempt:constant" && row["c8"]["unindexed_shared"] != true {
            Some("C3")
        } else if !row["c5"].is_null() {
            Some("C5")
        } else if !row["c8"].is_null() {
            Some("C8")
        } else {
            None
        };
        row["checked_drop_use"] = json!(placement == "checked_drop_use");
        row["placement"] = placement;
        row["carve_out"] = json!(rule);
        row["disposition"] = json!(if row["proof"].is_number() {
            "stated"
        } else {
            rule.unwrap_or("missing")
        });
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

// Full equality with a native read and installation. In particular,
// selected is not always source, the final store can be projected,
// and a reference is not a copy of its referent.
fn check_delivery(
    t: &crate::facts::draw_model::transfers::Transfer,
    p: &verify::Proven,
    d: &Delivery,
) -> bool {
    use crate::facts::value_flow::ReturnPart as R;
    use rustc_middle::mir::RETURN_PLACE;
    let pr = &t.proof;
    if matches!(d.parcel, Some(Parcel::Success { .. })) {
        return false;
    }
    let selected = !d.selection.is_empty();
    let witness = if d.source_side || d.receipt {
        d.read
    } else {
        let Some(at) = p.delivery() else { return false };
        at
    };
    let target = d
        .selector
        .and_then(|i| d.selection.get(i).copied())
        .unwrap_or(witness);
    let common = !selected
        && (d.read == witness || d.same_arm)
        && !d.source_side
        && !d.receipt
        && matches!(p.cue(),Some(Cue::AfterJoin{target:x,incoming,..}) if incoming.len()>1 && *x==format!("{target:?}"));
    let union = common
        || matches!(p.cue(),Some(Cue::Frontier{target:x,edges,..}) if !edges.is_empty() && *x==format!("{target:?}"));
    if (t.alternative || selected)
        && ((p.arm().is_none() && !union)
            || p.cue().is_none()
            || t.pattern_alternative && d.or_pattern.as_deref() != Some(&format!("{target:?}"))
            || pr.final_at != Some(d.read)
                && !(d.source_side || d.receipt || selected || d.same_arm))
    {
        return false;
    }
    let select_vector = matches!(d.parcel, Some(Parcel::Vector { .. }))
        && selected
        && d.selection.len() == 1
        && p.route().iter().rev().nth(1) == d.selection.first();
    let extracted_product = d.extracted
        && !d.components.is_empty()
        && d.selector == Some(0)
        && !d.source_side
        && !d.receipt
        && matches!(d.selection.as_slice(),[pack,start] if *start==d.read &&
            p.route().ends_with(&[*start,*pack,witness]));
    let selected_product = extracted_product
        || selected
            && d.selection.len() == 1
            && !d.components.is_empty()
            && !d.extracted
            && d.selector == Some(0)
            && !d.receipt
            && !d.source_side
            && p.route().iter().rev().nth(1) == d.selection.first()
            && p.route()
                .iter()
                .skip_while(|&&x| x != d.read)
                .any(|x| d.selection.first() == Some(x));
    if d.selector.is_some() != selected
        || selected
            && ((!select_vector && !selected_product && d.selection != d.definitions)
                || d.selector
                    .is_none_or(|i| i >= d.selection.len() || !p.route().contains(&d.selection[i])))
    {
        return false;
    }
    if let Some(Parcel::Vector {
        unique: Some(def),
        outer,
        pack,
        ..
    }) = &d.parcel
    {
        let Some([call]) = pr.selected_by.as_deref() else {
            return false;
        };
        let Recipient::Binding { dest, .. } = &d.destination else {
            return false;
        };
        if selected
            || d.source_side
            || t.alternative
            || format!("{call:?}") != *def
            || p.route().iter().rev().nth(1 + usize::from(pack.is_some())) != Some(call)
            || pack.as_ref().is_some_and(|step| {
                outer.len() != 1
                    || p.route()
                        .iter()
                        .rev()
                        .nth(1)
                        .is_none_or(|a| format!("{a:?}") != *step)
            })
            || !dest.components.iter().eq(outer.iter().chain(&d.components))
        {
            return false;
        }
    } else if pr.selected_by.as_ref() != selected.then_some(&d.selection) {
        return false;
    }
    if d.source_side != t.source_side
        || d.input != pr.source
        || d.operand != pr.operand
        || d.definitions != pr.definitions
        || !d.receipt && pr.read != Some(d.read)
        || d.receipt && pr.read.is_some()
        || d.components.len() != pr.destination_component.len()
        || p.delivery() != pr.final_at
    {
        return false;
    }
    let Some(last) = p.delivery() else {
        return false;
    };
    let at = if d.source_side || d.receipt {
        d.read
    } else {
        last
    };
    if !matches!(p.domain().witness,MarkWitness::Point(Cut::At(a)|Cut::AfterNormal(a)) if a==at)
        || !p.route().contains(&d.read)
    {
        return false;
    }
    if !d
        .components
        .iter()
        .zip(&pr.destination_component)
        .all(|(c, r)| match (c, r) {
            (Component::Tuple(i), R::Tuple(j))
            | (Component::Array { index: i, .. }, R::Array(j)) => i == j,
            (
                Component::Variant {
                    variant_name,
                    index,
                    arity,
                    ..
                },
                R::Variant(v, i, n),
            ) => variant_name == v && i == index && n == arity,
            (Component::Field { index, field, adt }, R::Field(i, t, f)) => {
                index == i && field == f && adt == t
            }
            _ => false,
        })
    {
        return false;
    }
    let (selected, producer) = match &d.parcel {
        Some(Parcel::Calculation { input_slot, .. }) => {
            if !t.returned
                || d.read != last
                || d.source_side
                || d.receipt
                || *input_slot > 1
                || d.definitions.is_empty()
                || !matches!(&d.origin,ItemOrigin::Binding{place,mode:Pass::Copy}
                    if d.input.as_ref()==Some(&place.id))
            {
                return false;
            }
            (None, None)
        }
        Some(Parcel::TemporaryLoan { producer }) => {
            if d.source_side
                || d.receipt
                || d.definitions.is_empty()
                || !matches!(p.route().first(),Some(at) if format!("{at:?}")==*producer)
                || !matches!(&d.origin,ItemOrigin::Borrow{producer:Some(call),issue,..} if call==producer && d.definitions.contains(issue))
            {
                return false;
            }
            (None, None)
        }
        Some(Parcel::ReturnBorrow { producer, via }) => {
            if !t.returned
                || d.read != last
                || d.source_side
                || d.receipt
                || via.is_empty()
                || !p
                    .route()
                    .iter()
                    .copied()
                    .eq(via.iter().rev().copied().chain([last]))
                || producer
                    .as_ref()
                    .is_some_and(|x| via.last().map(|y| format!("{y:?}")).as_ref() != Some(x))
                || !matches!(&d.origin,ItemOrigin::Borrow{producer:call,issue,..} if call==producer && *issue==last)
            {
                return false;
            }
            (None, None)
        }
        Some(Parcel::Carried { from, producer, .. }) => {
            if t.how != "carried"
                || d.mode != Pass::Move
                || pr.producer.map(|x| format!("{x:?}")) != *producer
            {
                return false;
            }
            (Some(from), pr.producer)
        }
        Some(Parcel::Contents { issue, via }) => {
            if t.how != "holds"
                || d.input.as_ref() != Some(&issue.source.id)
                || via.is_empty()
                || !p.route().iter().rev().skip(1).eq(via)
            {
                return false;
            }
            (None, None)
        }
        _ => match &d.origin {
            ItemOrigin::Projection { part, producer, .. } => (
                Some(&part.id),
                (!selected || select_vector || selected_product).then_some(*producer),
            ),
            ItemOrigin::Binding { place, .. } => (Some(&place.id), None),
            ItemOrigin::Borrow {
                source, producer, ..
            } => {
                let call = d
                    .definitions
                    .last()
                    .copied()
                    .filter(|x| Some(format!("{x:?}")) == *producer);
                if call.is_some() != producer.is_some() {
                    return false;
                }
                (
                    d.source_side.then_some(&source.id),
                    call.filter(|_| !selected || select_vector || selected_product),
                )
            }
            ItemOrigin::Call { producer, slot, .. } => (
                Some(slot),
                (!selected || select_vector || selected_product).then_some(*producer),
            ),
            _ => (None, None),
        },
    };
    if pr.selected.as_ref() != selected || pr.producer != producer {
        return false;
    }
    let returning = match &d.destination {
        Recipient::Binding { root, .. } => {
            if pr.store.as_ref() != Some(root) || pr.argument.is_some() {
                return false;
            }
            // A vector element is installed into the vector.
            // The vector, not the element, goes to the caller.
            if root.local == RETURN_PLACE && matches!(d.parcel, Some(Parcel::Vector { .. })) {
                if d.source_side
                    || d.receipt
                    || !matches!(d.components.first(), Some(Component::Array { .. }))
                {
                    return false;
                }
                false
            } else {
                root.local == RETURN_PLACE
            }
        }
        Recipient::Argument { slot, .. } => {
            if pr.argument != Some(*slot) || pr.store.is_some() {
                return false;
            }
            false
        }
    };
    if t.returned != returning {
        return false;
    }
    let mode = match (&d.origin, &d.destination, d.mode) {
        _ if matches!(d.parcel, Some(Parcel::YieldCopy)) => {
            if d.read != last
                || d.source_side
                || d.receipt
                || d.mode != Pass::Copy
                || !matches!(&d.origin,ItemOrigin::Projection{producer,part,..}
                    if p.route()==[*producer,last] && d.input.as_ref()==Some(&part.id))
            {
                return false;
            }
            "shared"
        }
        _ if matches!(d.parcel, Some(Parcel::YieldLoan { .. })) => {
            if d.read != last
                || d.source_side
                || d.receipt
                || !matches!(&d.origin,
                ItemOrigin::Projection{producer,part,..} if p.route()==[*producer,last] && d.input.as_ref()==Some(&part.id))
            {
                return false;
            }
            if matches!(
                d.parcel,
                Some(Parcel::YieldLoan {
                    kind: LoanKind::Mutable,
                    ..
                })
            ) {
                "mut"
            } else {
                "shared"
            }
        }
        _ if matches!(d.parcel, Some(Parcel::Constant { .. })) => "constant",
        _ if matches!(d.parcel, Some(Parcel::Contents { .. })) => "holds",
        _ if matches!(d.parcel, Some(Parcel::Carried { .. })) => "carried",
        _ if d.receipt && !returning => "receipt",
        _ if returning && !d.source_side => "return",
        (_, Recipient::Argument { .. }, _) if !d.source_side => "argument",
        (
            ItemOrigin::Borrow {
                kind: LoanKind::Shared,
                ..
            },
            _,
            _,
        ) if d.source_side => "shared",
        (
            ItemOrigin::Borrow {
                kind: LoanKind::Mutable,
                ..
            },
            _,
            _,
        ) if d.source_side => "mut",
        (_, _, Pass::Move) => "move",
        (_, _, Pass::Copy | Pass::ByValue) => "copy",
    };
    let staged =
        d.read != last && ((d.source_side && !returning && pr.argument.is_none()) || d.receipt);
    t.staged == (staged || d.binding_read.is_some()) && t.how == mode
}

fn success_stmt(p: &verify::Proven, ids: &BTreeMap<u32, &SingleBody>) -> Option<String> {
    use crate::facts::effects::{EffectKind, EffectSlot};
    use crate::facts::draw_model::{sites, Arrow};
    let Fact::Handoff { delivery: d } = p.fact() else {
        return None;
    };
    let Parcel::Success {
        arrow,
        local,
        arrival,
    } = d.parcel.as_ref()?
    else {
        return None;
    };
    let id = p.domain().body.def_index();
    let b = ids.get(&id)?;
    let r = b.model.arrow_records.get(*arrow)?;
    let effect = r.effect.as_ref()?;
    let at = r.at?;
    if effect.occurrence.at != at
        || r.body.def_index() != id
        || effect.body != r.body
        || r.source_place.as_ref() != Some(local)
        || d.input.as_ref() != Some(local)
        || !p.route().contains(&d.read)
        || !matches!(
            (effect.role, d.mode),
            (EffectKind::Copy, Pass::Copy) | (EffectKind::Move, Pass::Move)
        )
        || !matches!(p.domain().witness,MarkWitness::Point(Cut::At(a)) if a==at)
    {
        return None;
    }
    match (&r.arrow, &d.destination) {
        (Arrow::Return { .. }, Recipient::Binding { root, .. })
            if root.local == rustc_middle::mir::RETURN_PLACE =>
        {
            ()
        }
        (Arrow::Copy { to, .. } | Arrow::Move { to, .. }, Recipient::Argument { .. })
            if to.call_at() == p.delivery() =>
        {
            ()
        }
        _ => return None,
    }
    match (&effect.slot, arrival) {
        (EffectSlot::Place(x), None) if d.source_side && d.read == at && x == local => (),
        (EffectSlot::Operand(i), Some(n))
            if !d.source_side
                && Some(at) == p.delivery()
                && matches!(d.destination,Recipient::Argument{slot,..} if slot==*i)
                && *n == format!("{:?}", effect.occurrence.successor?) =>
        {
            ()
        }
        _ => return None,
    }
    Some(sites::try_stmt(id, effect))
}

fn restored_read(c: &Value, log: &svg::Audit, ids: &BTreeMap<u32, &SingleBody>) -> Option<String> {
    use crate::facts::effects::{EffectKind, EffectSlot};
    use crate::facts::draw_model::sites;
    let tag = c["original_stmt"].as_str()?;
    let id = tag.split_once('#')?.0.parse::<u32>().ok()?;
    let b = ids.get(&id)?;
    if c["rule"] != "CENSUS.TRANSFER"
        || c["fn_line"] != b.fn_line
        || c["disposition"] != "folded:try"
    {
        return None;
    }
    let mut matches = b.model.transfer_inventory.iter().filter(|t| {
        t.runs
            && t.id.body.def_index() == id
            && sites::effect_stmt(&t.id) == tag
            && c["effect"] == json!(t.id)
    });
    let e = &matches.next()?.id;
    let EffectSlot::Place(place) = &e.slot else {
        return None;
    };
    if matches.next().is_some()
        || e.role != EffectKind::Copy
        || e.occurrence.exit.is_some()
        || e.occurrence.successor.is_some()
    {
        return None;
    }
    let expected = sites::try_stmt(id, e);
    log.printed.iter().any(|p|matches!(p.fact(),Fact::Handoff{delivery:d} if
        d.read==e.occurrence.at && d.mode==Pass::Copy && d.input.as_ref()==Some(place) &&
        matches!(&d.destination,Recipient::Binding{root,..} if root.local==rustc_middle::mir::RETURN_PLACE)
        && success_stmt(p,ids).as_ref()==Some(&expected))).then(||tag.to_owned())
}
