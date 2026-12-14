//! The same independent checker as the corpus oracle, on this rustc
//! invocation's MIR. The separate test driver repeats the check on the
//! emitted panels using a fresh compilation.
#![allow(dead_code)]
mod paths;
mod surface;
mod witness;
include!("claims.rs");

pub(crate) struct Checker<'a>(BTreeMap<u32, paths::Graph<'a>>);
impl<'a> Checker<'a> {
    pub fn new(bodies: &'a [Body]) -> Self {
        Self(
            bodies
                .iter()
                .filter_map(|b| Some((b.mir.id?, paths::Graph::new(b, bodies))))
                .collect(),
        )
    }
    pub fn caller_sentence(&self, body: u32, local: u32, point: &str) -> Option<String> {
        let obs = witness::parse(point)?;
        let [o] = obs.as_slice() else { return None };
        paths::borrowing::caller(self.0.get(&body)?, o.start.at, local)?.sentence()
    }

    pub fn reference_type(&self, body: u32, local: u32) -> Option<&str> {
        self.0
            .get(&body)?
            .b
            .mir
            .ref_types
            .get(&local)
            .map(String::as_str)
    }

    pub fn check(&self, record: &mut Value) {
        if record["claims"].as_array().is_none_or(Vec::is_empty) {
            return;
        }
        let r = surface::Record::deserialize(&*record).expect("renderer record");
        for (i, (c, slot)) in r
            .claims
            .iter()
            .zip(r.slots.as_deref().unwrap_or_default())
            .enumerate()
        {
            let result = match (self.0.get(&c.body), witness::parse(&c.witness)) {
                (Some(g), Some(obs)) if c.validate(&obs, &r.kind).is_ok() => {
                    let verdict = evaluate(g, c, &obs, &r, &slot.text);
                    if c.template == "last_use.one"
                        && matches!(verdict, Verdict::Fail(_))
                        && paths::packed_borrow(g, c, &obs, &slot.text)
                    {
                        record["packed_borrow"] = Value::Bool(true);
                    }
                    verdict
                }
                _ => Verdict::Skip("missing compiler evidence"),
            };
            record["claims"][i]["oracle"] = Value::from(match result {
                Verdict::Pass(_) => "pass",
                Verdict::Fail(_) => "fail",
                Verdict::Skip(_) => "skip",
            });
        }
    }
}
