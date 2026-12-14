//! Point operands carried with their own producer clause. Allocate their
//! IDs separately so adding a point proof doesn't renumber solver claims.
use super::*;
use rustc_middle::mir::{Local, Location};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy)]
pub(crate) enum Point {
    Caller,
    Parameter,
    Issue(usize),
}
impl Point {
    pub(crate) fn token(self, body: &SingleBody, local: Local, slot: &str, at: Location) -> String {
        let point = (
            self,
            body.function.body.index.as_u32(),
            local.as_u32(),
            slot,
            format!("{at:?}"),
        );
        format!("@point:{}", serde_json::to_string(&point).unwrap())
    }
}

pub(super) fn bind(tokens: &[String], facts: &CrateFacts, record: &mut Value, next: &mut u32) {
    if !record["claims"].as_array().is_some_and(Vec::is_empty) || record["range"].is_null() {
        return;
    }
    let mut seen = std::collections::BTreeSet::new();
    for t in tokens {
        let Some(data) = t.strip_prefix("@point:") else {
            continue;
        };
        if !seen.insert(data) {
            continue;
        }
        let (point, body, local, slot, at): (Point, u32, u32, String, String) =
            serde_json::from_str(data).unwrap();
        let Some(f) = facts
            .bodies
            .iter()
            .find(|f| f.def_id.index.as_u32() == body)
        else {
            continue;
        };
        // Folding can replace the clause entirely. Do not assign an
        // issue to a copy, a plain call argument or a staging statement.
        let text = record["text"].as_str().unwrap();
        match point {
            Point::Caller if !text.contains(" points to is ") => continue,
            Point::Issue(_) if !text.contains("borrow") && !text.contains(" reference to ") => {
                continue;
            }
            _ => (),
        }
        let (name, pred, loan) = match point {
            Point::Caller => ("borrow.caller", "Caller", None),
            Point::Parameter => ("borrow.parameter", "Parameter", None),
            Point::Issue(k) => {
                // Untracked shared reborrows have an Rvalue::Ref but no
                // BorrowIndex. Never publish a synthetic id as rustc's.
                let tracked = f
                    .loan_origin(k)
                    .is_some_and(|i| i.source != crate::facts::schema::LoanSource::Untracked);
                ("borrow.issue", "Issue", tracked.then_some(k))
            }
        };
        let slot = crate::expr_visitor_utils::display_text(&slot);
        let start = record["range"][0].as_u64().unwrap() as usize;
        let sr =
            locate(record["text"].as_str().unwrap(), &slot).map(|[a, b]| [a + start, b + start]);
        record["slots"]
            .as_array_mut()
            .unwrap()
            .push(json!({"range":sr,"text":slot}));
        let force = if record["qualifier"] == "" {
            "Universal"
        } else {
            "Conditional"
        };
        *next -= 1;
        record["claims"].as_array_mut().unwrap().push(json!({
            "id":format!("{body}:{next}"),"body":body,"function":f.func,
            "template":name,"family":"Borrow","subject":{"binding":local,"loan":loan,"issue":matches!(point,Point::Issue(_)).then_some(&at)},
            "predicate":format!("Borrow({pred})"),"kind":"EventAtMark",
            "marks":[format!("Operand({at})")],"witness":format!("Point(At({at}))"),
            "view":"Runtime","window":"At","stated":{"force":force,"asserted":[]},
            "support":{"atoms":[],"yes":[],"no":[],"maybe":[],"unknown":[],"cutoffs":0,"invalid":0},
            "evidence":[],"audit":"unassessed","selected":[],"exhausted":false
        }));
    }
}

// Propose the tied-parameter form only from the actual operand. The
// subject/slot still identifies the original dot (possibly a local).
// Every contributor must independently prove the new sentence.
pub(super) fn caller(record: &Value, checker: &crate::text_oracle::Checker) -> Option<Value> {
    let c = &record["claims"][0];
    if c["template"] != "borrow.caller" {
        return None;
    }
    let words = checker.caller_sentence(
        c["body"].as_u64()? as u32,
        c["subject"]["binding"].as_u64()? as u32,
        c["witness"].as_str()?,
    )?;
    let mut alt = record.clone();
    let text = record["text"].as_str()?;
    let lead = if text.starts_with("the ") {
        "the"
    } else {
        "The"
    };
    let end = if text.ends_with('.') { "." } else { "" };
    alt["text"] = json!(format!("{lead} {words}{end}"));
    checked(alt, checker)
}

// Retain the binding and its compiler-proven type if the return path
// or source lifetime could not be established. Check the replacement
// before splicing it into the carrier. Type is invariant under aliasing.
pub(super) fn narrower(record: &Value, checker: &crate::text_oracle::Checker) -> Option<Value> {
    let claims = record["claims"].as_array()?;
    if !claims
        .iter()
        .any(|c| c["template"] == "borrow.caller" && c["oracle"] != "pass")
    {
        return None;
    }
    let mut alt = record.clone();
    let slot = alt["slots"][0]["text"].as_str()?.to_owned();
    let ty = checker.reference_type(
        claims[0]["body"].as_u64()? as u32,
        claims[0]["subject"]["binding"].as_u64()? as u32,
    )?;
    let text = record["text"].as_str()?;
    let lead = if text.starts_with("the ") {
        "the"
    } else {
        "The"
    };
    let end = if text.ends_with('.') { "." } else { "" };
    alt["text"] = json!(format!("{lead} type of {slot} is {ty}{end}"));
    for c in alt["claims"].as_array_mut()? {
        c["template"] = json!("borrow.type");
        c["predicate"] = json!("Borrow(Type)");
    }
    checked(alt, checker)
}

fn checked(mut alt: Value, checker: &crate::text_oracle::Checker) -> Option<Value> {
    checker.check(&mut alt);
    alt["claims"]
        .as_array()?
        .iter()
        .all(|c| c["oracle"] == "pass")
        .then_some(alt)
}
