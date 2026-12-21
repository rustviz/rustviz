//! The same independent checker as the corpus oracle, on this rustc
//! invocation's MIR. The separate test driver repeats the check on the
//! emitted panels using a fresh compilation.
#![allow(dead_code)]
pub(crate) mod v2;
mod paths;
mod surface;
pub(crate) use surface::Forks;
mod witness;
include!("claims.rs");
pub(crate) use obligations::relations;

// paths::fam1 is also compiled by the standalone corpus oracle.
type VisitSet<T> = rustc_data_structures::fx::FxHashSet<T>;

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
    pub fn reference_type(&self, body: u32, local: u32) -> Option<&str> {
        self.0
            .get(&body)?
            .b
            .mir
            .ref_types
            .get(&local)
            .map(String::as_str)
    }

    // A prior escape of either operand can change the reference
    // transferred by a swap. Preserve the ordinary simple swap model.
    pub fn changed_by_call(&self, value: &Value) -> bool {
        let Ok(c) = Claim::deserialize(value) else {
            return false;
        };
        let Some(g) = self.0.get(&c.body) else {
            return false;
        };
        let Some(obs) = witness::parse(&c.witness) else {
            return false;
        };
        let m = &g.b.mir;
        let h = c.subject.binding;
        m.exposed.contains_key(&h)
            && m.exposed.values().any(|v| v.len() > 1)
            && obs.iter().any(|o| {
                o.start.via.is_some_and(|at| {
                    m.steps.get(&at).is_some_and(|s| {
                        s.operation.starts_with("call:")
                            && s.inputs.iter().filter(|i| i.ty == "mut").count() > 1
                    })
                })
            })
    }

    /// A reference slot can be changed, or the observed interval
    /// can have no running interior. In either case a statement about
    /// what it holds *throughout* needs separate proof. This is a
    /// display veto only. It never grants a positive verdict.
    pub fn unstable(&self, value: &Value, named: Option<&str>) -> bool {
        let Ok(c) = Claim::deserialize(value) else {
            return true;
        };
        let Some(g) = self.0.get(&c.body) else {
            return true;
        };
        let m = &g.b.mir;
        let Some(obs) = witness::parse(&c.witness) else {
            return true;
        };
        let empty = obs.is_empty() || obs.iter().any(|o| o.stops.contains(&o.start));
        if c.template == "binding.holds" {
            if !c.subject.fields.is_empty() {
                return false;
            }
            let h = c.subject.binding;
            return empty
                || self.changed_by_call(value)
                || m.mutable.contains(&h)
                    && !m.input_refs.contains(&h)
                    && obs
                        .iter()
                        .any(|o| !o.avoid.is_empty() && !o.stops.is_empty())
                    && !m.derived.iter().any(|&(v, _)| v == h)
                    && m.steps
                        .values()
                        .filter(|s| s.dest.as_ref().is_some_and(|d| d.0 == h && d.1 == "_"))
                        .nth(1)
                        .is_some();
        }
        let Some(issue) = c.subject.issue.as_deref().and_then(witness::loc) else {
            return false;
        };
        let Some((holder, _, _)) = m.steps.get(&issue).and_then(|s| s.dest.as_ref()) else {
            return false;
        };
        m.bindings.keys().any(|h| {
            m.numbered
                .get(h)
                .or_else(|| m.names.get(h))
                .map(String::as_str)
                == named
                && (m.exposed.contains_key(h)
                    || m.steps.values().any(|s| {
                        s.inputs
                            .iter()
                            .any(|i| i.local == *h && i.path == "_" && i.mode == "mut")
                    })
                    || h == holder
                        && m.refs.contains(h)
                        && (empty
                            || m.steps.values().any(|s| {
                                s.inputs
                                    .iter()
                                    .any(|i| i.local == *holder && i.mode == "move")
                            })))
        })
    }

    pub fn check(&self, record: &mut Value) {
        self.check_at(record, None);
    }

    pub fn check_at(&self, record: &mut Value, drawing: Option<(&Forks, roxmltree::Node<'_, '_>)>) {
        if record["claims"].as_array().is_none_or(Vec::is_empty) {
            return;
        }
        let mut r = surface::Record::deserialize(&*record).expect("renderer record");
        if let Some((forks, node)) = drawing {
            r.observe_fork(forks, node);
        }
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
