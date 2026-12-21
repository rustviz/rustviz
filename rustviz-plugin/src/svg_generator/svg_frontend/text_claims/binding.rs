//! Whole binding propositions. Carry compiler identities from the producer
//! through folding, just as for borrow points. A stroke carries a separate
//! obligation for each contributing run, including unresolved ones.
use super::*;
use rustc_middle::mir::{Local, Location};

impl Binding {
    pub(crate) fn fields(place: &crate::facts::schema::PlaceId) -> Option<Vec<usize>> {
        use crate::facts::schema::EndProjection;
        place
            .projection
            .iter()
            .map(|p| match p {
                EndProjection::Field(i) => Some(*i),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn token(self, body: &SingleBody, local: Local, slot: &str) -> String {
        body.claims.as_ref().map_or_else(String::new, |reg| {
            reg.binding(&body.model, self, local, slot)
        })
    }
}

pub(super) fn bind(
    tokens: &[String],
    bodies: &[SingleBody],
    facts: &CrateFacts,
    record: &mut Value,
    next: &mut u32,
) {
    if !record["claims"].as_array().is_some_and(Vec::is_empty) || record["range"].is_null() {
        return;
    }
    let mut seen = std::collections::BTreeSet::new();
    for data in tokens.iter().filter_map(|t| t.strip_prefix("@binding:")) {
        if !seen.insert(data) {
            continue;
        }
        let (body, id) = data.split_once(':').unwrap();
        let body = body.parse::<u32>().unwrap();
        let Some(b) = bodies
            .iter()
            .find(|b| b.function.body.index.as_u32() == body)
        else {
            continue;
        };
        let (binding, local, slot) = b
            .claims
            .as_ref()
            .unwrap()
            .binding_request(id.parse().unwrap());
        let local = local.as_u32();
        // The MIR return place is never a user binding.
        if local == 0 {
            continue;
        }
        let Some(f) = facts
            .bodies
            .iter()
            .find(|f| f.def_id.index.as_u32() == body)
        else {
            continue;
        };
        let slot = crate::expr_visitor_utils::display_text(&slot);
        let text = record["text"].as_str().unwrap();
        let start = record["range"][0].as_u64().unwrap() as usize;
        // The slot is at a fixed position in each template. A short
        // identifier may occur again inside another word.
        let prefix = match &binding {
            Binding::Install(..) if text.starts_with("The result of ") => {
                let Some((before, tail)) = text.rsplit_once(" moves into ") else {
                    continue;
                };
                if !tail
                    .strip_prefix(&slot)
                    .is_some_and(|s| s.starts_with("'s "))
                {
                    continue;
                }
                &text[..before.len() + " moves into ".len()]
            }
            Binding::Install(..)
                if text.starts_with("Copy from ") || text.starts_with("Move from ") =>
            {
                let body = text.strip_suffix('.').unwrap_or(text);
                let Some(before) = body.strip_suffix(&slot) else {
                    continue;
                };
                before
            }
            Binding::Consume(_) if text.starts_with("Part of ") => "Part of ",
            Binding::Last(..) if text.starts_with("This is the last use of this reference in ") => {
                "This is the last use of this reference in "
            }
            Binding::Last(..) => "This is the last use of this value in ",
            Binding::Drop(..)
                if text.starts_with("On this path, any initialized value still held by ") =>
            {
                "On this path, any initialized value still held by "
            }
            Binding::Format(_) => "A shared reference to ",
            Binding::Join(..) => "On every path that reaches this point, ",
            _ => "",
        };
        if slot.is_empty()
            || !text
                .strip_prefix(prefix)
                .is_some_and(|tail| tail.starts_with(&slot))
        {
            continue;
        }
        let start = start + prefix.len();
        let mut subject = json!({"binding":local});
        if let Binding::Install(_, path)
        | Binding::Join(_, path)
        | Binding::Fork(_, path)
        | Binding::Scope(_, path)
        | Binding::Drop(_, path)
        | Binding::Holds { fields: path, .. } = &binding
        {
            if !path.is_empty() {
                subject["fields"] = json!(path);
            }
        }
        let point = |template: &'static str,
                     predicate: &'static str,
                     kind: &'static str,
                     phase: &str,
                     at: Location| {
            (
                template,
                predicate,
                kind,
                vec![format!("Operand({at:?})")],
                format!("Point({phase}({at:?}))"),
                "At".to_owned(),
            )
        };
        let (template, predicate, kind, marks, home, window) = match binding {
            Binding::Declaration => point(
                "binding.declaration",
                "Declaration",
                "State",
                "Before",
                Location::START,
            ),
            Binding::Argument => point(
                "binding.argument",
                "Argument",
                "EventAtMark",
                "Before",
                Location::START,
            ),
            Binding::Install(at, _) => point(
                "binding.install",
                "Install",
                "EventAtMark",
                "AfterNormal",
                at,
            ),
            Binding::Join(at, _) => point("binding.join", "Join", "State", "Before", at),
            Binding::Fork(branch, _) => {
                let mut exits = f
                    .switches
                    .iter()
                    .filter(|e| e.branch.map(crate::facts::draw_model::branch_key) == Some(branch));
                let (Some(a), Some(b), None) = (exits.next(), exits.next(), exits.next()) else {
                    continue;
                };
                if a.edge.switch != b.edge.switch
                    || a.edge.successor == b.edge.successor
                    || !matches!((a.arm, b.arm), (Some(0), Some(1)) | (Some(1), Some(0)))
                {
                    continue;
                }
                subject["fork"] = json!(branch.0);
                point("binding.fork", "Fork", "EventAtMark", "At", a.edge.switch)
            }
            Binding::Consume(at) => point("binding.consume", "Consume", "EventAtMark", "At", at),
            Binding::Format(at) => point("binding.format", "Format", "EventAtMark", "At", at),
            Binding::Last(at, issue) => {
                if let Some(issue) = issue {
                    subject["issue"] = json!(format!("{issue:?}"));
                }
                point("binding.last", "LastUse", "EventAtMark", "At", at)
            }
            Binding::Scope(at, _) => point("binding.scope", "Scope", "EventAtMark", "At", at),
            Binding::Drop(at, _) => point("binding.drop", "Drop", "EventAtMark", "At", at),
            Binding::Bracket(mark) => {
                let home = claims::bracket(&b.model, mark)
                    .unwrap_or_else(|| claims::MarkWitness::Union(vec![]));
                (
                    "binding.bracket",
                    "Bracket",
                    "State",
                    vec![format!("{mark:?}")],
                    format!("{home:?}"),
                    "Throughout".to_string(),
                )
            }
            Binding::Holds {
                mark,
                segment,
                lent,
                ..
            } => {
                let home = mark
                    .zip(segment.as_ref())
                    .and_then(|(m, piece)| {
                        claims::stroke(&b.model, m, claims::View::Runtime, Some(piece))
                    })
                    .unwrap_or_else(|| claims::MarkWitness::Union(vec![]));
                let window = claims::stroke_window(claims::Window::Throughout, &home);
                if let Some(issue) = lent {
                    subject["issue"] = json!(format!("{issue:?}"));
                }
                (
                    if lent.is_some() {
                        "binding.lent"
                    } else {
                        "binding.holds"
                    },
                    if lent.is_some() { "Lent" } else { "Holds" },
                    "State",
                    mark.map(|m| format!("{m:?}")).into_iter().collect(),
                    format!("{home:?}"),
                    format!("{window:?}"),
                )
            }
        };
        record["slots"]
            .as_array_mut()
            .unwrap()
            .push(json!({"range":[start,start+slot.len()],"text":slot}));
        let force = if record["qualifier"] == "" {
            "Universal"
        } else {
            "Conditional"
        };
        let (family, predicate) = match template {
            "binding.last" => ("Borrow", "Borrow(LastUse)".to_owned()),
            "binding.scope" => ("Drop", "Drop(ScopeEnd)".to_owned()),
            "binding.drop" if !subject["fields"].is_null() => ("Drop", "Drop(Field)".to_owned()),
            "binding.drop" => ("Drop", "Drop(Whole)".to_owned()),
            "binding.consume" => ("Transfer", "Transfer(Consume)".to_owned()),
            "binding.format" => ("Transfer", "Transfer(Format)".to_owned()),
            _ => ("State", format!("State({predicate})")),
        };
        *next -= 1;
        record["claims"].as_array_mut().unwrap().push(json!({
            "id":format!("{body}:{next}"),"body":body,"function":f.func,
            "template":template,"family":family,"subject":subject,
            "predicate":predicate,"kind":kind,
            "marks":marks,"witness":home,
            "view":"Runtime","window":window,"stated":{"force":force,"asserted":[]},
            "support":{"atoms":[],"yes":[],"no":[],"maybe":[],"unknown":[],"cutoffs":0,"invalid":0},
            "evidence":[],"audit":"unassessed","selected":[],"exhausted":false
        }));
    }
}

// In a two-clause call, “it” in the permission clause is the argument
// of the first clause. Retain that exact text and recheck the transfer
// independently. Do not use the first verdict to prove the second.
pub(super) fn access(records: &mut [Value], text: &str, next: &mut u32) {
    let [first, second] = records else { return };
    let Some([claim]) = first["claims"].as_array().map(Vec::as_slice) else {
        return;
    };
    if claim["template"] != "flow.passed"
        || first["qualifier"] != ""
        || second["qualifier"] != ""
        || !second["claims"].as_array().is_some_and(Vec::is_empty)
    {
        return;
    }
    let (Some(before), Some(after)) = (first["text"].as_str(), second["text"].as_str()) else {
        return;
    };
    if !after.contains(" may read")
        || text != format!("{before} {after}")
        || first["range"] != json!([0, before.len()])
        || second["range"] != json!([before.len() + 1, text.len()])
    {
        return;
    }
    let mut copy = claim.clone();
    *next -= 1;
    copy["id"] = json!(format!("{}:{next}", claim["body"]));
    copy["template"] = json!("flow.access");
    copy["subject"]["antecedent"] = json!(before);
    second["claims"] = json!([copy]);
    second["slots"] = json!([{"text":first["slots"][0]["text"],"range":null}]);
}

/// The primary request supplies the typed operand and the observation.
/// Each additional relation gets a distinct ID and its own verdict. In
/// particular, do not copy the first claim's support or audit result.
pub(super) fn companions(record: &mut Value, next: &mut u32) {
    let Some([first]) = record["claims"].as_array().map(Vec::as_slice) else {
        return;
    };
    let qual = record["qualifier"].as_str().unwrap_or("");
    let qual_ok = if qual.is_empty() {
        first["stated"]["force"] == "Universal"
            && first["stated"]["asserted"]
                .as_array()
                .is_some_and(Vec::is_empty)
    } else {
        !record["qualifier_range"].is_null()
            && !record["text"].as_str().unwrap_or("").starts_with(qual)
            && first["stated"]["force"] == "Conditional"
            && first["stated"]["asserted"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
    };
    if !qual_ok
        || record["range"].is_null()
        || first["kind"] != "EventAtMark" && first["kind"] != "State"
    {
        return;
    }
    let Some(slot) = record["slots"][0]["text"].as_str() else {
        return;
    };
    let relations = crate::text_oracle::relations(
        first["template"].as_str().unwrap(),
        record["text"].as_str().unwrap(),
        slot,
    );
    if relations.is_empty() {
        return;
    }
    let kind = record["kind"].as_str().unwrap();
    let supported = match first["template"].as_str().unwrap() {
        "binding.holds" | "binding.lent" => matches!(kind, "line" | "branch_line"),
        "binding.bracket" => kind == "bracket",
        "borrow.end" => matches!(kind, "dot" | "arrow") && !first["subject"]["loan"].is_null(),
        "borrow.origin" => kind == "dot" && !first["subject"]["issue"].is_null(),
        "flow.passed" | "borrow.issue" => {
            matches!(kind, "call" | "dot" | "arrow")
                && (relations[0].metadata().0 != "borrow.receiver" || kind != "arrow")
                && (relations[0].metadata().0 != "borrow.target" || kind == "arrow")
        }
        "init.staged" => matches!(kind, "line" | "branch_line"),
        "binding.drop" | "binding.consume" | "binding.join" => kind == "dot",
        "flow.access" => kind == "call",
        "flow.returned" => matches!(kind, "dot" | "arrow"),
        "binding.install" | "flow.moved" | "flow.copied" => matches!(kind,"dot"|"arrow"),
        _ => false,
    };
    if !supported {
        return;
    }
    let body = first["body"].as_u64().unwrap();
    let mut claim = json!({
        "body":body,"function":first["function"],"subject":first["subject"],
        "kind":first["kind"],"marks":first["marks"],"witness":first["witness"],
        "view":"Runtime","window":first["window"],"stated":first["stated"],
        "support":{"atoms":[],"yes":[],"no":[],"maybe":[],"unknown":[],"cutoffs":0,"invalid":0},
        "evidence":[],"audit":"unassessed","selected":[],"exhausted":false
    });
    if let Some(segment) = first.get("segment") {
        claim["segment"] = segment.clone();
    }
    if let Some(completion) = first.get("completion") {
        claim["completion"] = completion.clone();
    }
    let slot = record["slots"][0].clone();
    for relation in relations {
        let (template, family, predicate) = relation.metadata();
        *next -= 1;
        claim["id"] = json!(format!("{body}:{next}"));
        claim["template"] = json!(template);
        claim["family"] = json!(family);
        claim["predicate"] = json!(predicate);
        record["slots"].as_array_mut().unwrap().push(slot.clone());
        record["claims"].as_array_mut().unwrap().push(claim.clone());
    }
}
