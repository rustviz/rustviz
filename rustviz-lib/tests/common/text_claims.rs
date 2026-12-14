//! Test-only v1 text oracle. The producer supplies propositions, never
//! truth. All paths, operands, definitions and uses come from rustc.
//! TEXT_ORACLE_LEDGER=/path writes a physical claim ledger as JSON lines.

mod fam3;
mod fam4;
mod fam5;

mod paths;
mod surface;
mod witness;
use super::holders::{self, Body, Loc};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use witness::Obs;

#[derive(Deserialize, Debug)]
struct Subject {
    flow: Option<Value>,
    loan: Option<u32>,
    issue: Option<String>,
    origin: Option<Value>,
    binding: u32,
}
#[derive(Deserialize, Debug)]
struct Stated {
    force: String,
    asserted: Vec<Vec<(u32, u32)>>,
}
#[derive(Deserialize, Debug)]
struct Computed {
    old: String,
    force: String,
}
#[derive(Deserialize, Debug)]
struct Evidence {
    obs: usize,
    at: String,
    incoming: Option<String>,
    local: u32,
    atoms: Vec<usize>,
}
#[derive(Deserialize, Debug)]
struct Atom {
    obs: usize,
    guards: Vec<String>,
}
#[derive(Deserialize, Debug)]
struct Support {
    atoms: Vec<Atom>,
    yes: Vec<usize>,
    no: Vec<usize>,
    maybe: Vec<usize>,
    unknown: Vec<usize>,
    cutoffs: u64,
    invalid: u64,
}
#[derive(Deserialize, Debug)]
struct Claim {
    id: String,
    body: u32,
    function: String,
    template: String,
    family: String,
    subject: Subject,
    predicate: String,
    kind: String,
    marks: Vec<String>,
    witness: String,
    view: String,
    window: String,
    completion: Option<String>,
    audit: String,
    exhausted: bool,
    segment: Option<(u32, u32, Vec<(String, u32)>)>,
    stated: Stated,
    support: Support,
    evidence: Vec<Evidence>,
    computed: Option<Computed>,
    selected: Vec<usize>,
}
#[derive(Debug)]
enum Verdict {
    Pass(String),
    Fail(String),
    Skip(&'static str),
}

fn require(ok: bool, why: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(why.into())
    }
}

impl Claim {
    // The support is an assertion to check, never the source of possible paths.
    fn validate(&self, obs: &[Obs], carrier: &str) -> Result<(), String> {
        let (family, pred, kind, window, site) = match self.template.as_str() {
            "last_use.path" | "last_use.one" | "last_use.some" => {
                ("Borrow", "Borrow(LastUse)", "EventAtMark", "At", "dot")
            }
            t if t.starts_with("borrow.") => {
                let (p, kind) = match t {
                    "borrow.in_use" => ("Borrow(InUse)", "State"),
                    "borrow.other_path" => ("Borrow(OtherPath)", "State"),
                    "borrow.already_over" => ("Borrow(AlreadyOver)", "State"),
                    "borrow.received" => ("Borrow(Received)", "EventAtMark"),
                    "borrow.chain_origin" => ("Borrow(ChainOrigin)", "EventAtMark"),
                    "borrow.end" => ("Borrow(End)", "EventAtMark"),
                    "borrow.continues" => ("Borrow(Continues)", "State"),
                    "borrow.held" => ("Borrow(Held)", "State"),
                    "borrow.stops" => ("Borrow(Stops)", "EventAtMark"),
                    "borrow.origin" => ("Borrow(Origin)", "EventAtMark"),
                    "borrow.last_holder" => ("Borrow(LastHolderUse)", "EventAtMark"),
                    _ => return Err("unknown loan predicate".into()),
                };
                require(self.subject.loan.is_some(), "missing loan")?;
                if matches!(t, "borrow.in_use" | "borrow.other_path") {
                    ("Borrow", p, kind, "Throughout", "stroke")
                } else {
                    ("Borrow", p, kind, "At", if carrier == "arrow" { "arrow" } else { "dot" })
                }
            }
            "owns" => ("State", "State(Owns)", "State", "Throughout", "stroke"),
            "scope_end" => ("Drop", "Drop(ScopeEnd)", "EventAtMark", "At", "dot"),
            "init.staged" => (
                "Staging",
                "Staging(Init { staged: true })",
                "EventAtMark",
                "Throughout",
                "stroke",
            ),
            t if t.starts_with("flow.") => {
                let op = match t {
                    "flow.passed" => "PassedByRef",
                    "flow.moved" => "Moved",
                    "flow.copied" => "Copied",
                    "flow.stored" => "StoredInto",
                    "flow.capture" => "Captured",
                    "flow.write" => "WrittenThrough",
                    "flow.returned" => "Returned",
                    "flow.iterator" => "IteratorInput",
                    "flow.return_ref" => "ReturnedRef",
                    "flow.called" => "Called",
                    _ => return Err("unknown transfer predicate".into()),
                };
                require(
                    self.subject.flow.as_ref().is_some_and(|v| v[op].is_object())
                        && self.predicate.starts_with(&format!("Transfer({op} {{ ")),
                    "transfer subject",
                )?;
                ("Transfer", self.predicate.as_str(), "EventAtMark", "At", "operand")
            }
            "moved.unusable" => ("Transfer", "Transfer(UnusableAfterCall)", "EventAtMark", "At", "arrow"),
            "moved" => {
                let transfer = self
                    .predicate
                    .strip_prefix("Transfer(Moved(TransferId(")
                    .and_then(|s| s.strip_suffix(")))"))
                    .and_then(|s| s.parse::<u32>().ok());
                require(transfer.is_some(), "move predicate")?;
                ("Transfer", self.predicate.as_str(), "EventAtMark", "At", "arrow")
            }
            _ => return Err("unsupported v1 template".into()),
        };
        let point_stroke = site == "stroke" && !obs.is_empty() && obs.iter().all(|o| o.stops.is_empty());
        let window = if point_stroke { "At" } else { window };
        require(
            self.id
                .split_once(':')
                .is_some_and(|(b, i)| b.parse() == Ok(self.body) && i.parse::<u32>().is_ok())
                && !self.function.is_empty()
                && self.subject.binding != 0,
            "claim identity",
        )?;
        require(
            self.family == family
                && self.predicate == pred
                && self.kind == kind
                && self.window == window
                && self.view == "Runtime",
            "predicate/view/window",
        )?;
        require(
            match site {
                "stroke" => matches!(carrier, "line" | "branch_line"),
                "operand" => matches!(carrier, "arrow" | "fn" | "call" | "dot" | "line" | "branch_line" | "note"),
                _ => site == carrier,
            },
            "wrong carrier",
        )?;
        require(self.marks.iter().all(|mark| witness::mark(mark, site)), "wrong mark")?;
        require(
            obs.iter().all(|o| {
                if site == "stroke" && !point_stroke {
                    !o.stops.is_empty()
                } else {
                    o.stops.is_empty()
                }
            }),
            "point/span mismatch",
        )?;
        require(
            self.completion
                .as_ref()
                .is_none_or(|s| self.template == "init.staged" && witness::loc(s).is_some()),
            "invalid completion",
        )?;
        require(
            matches!(self.stated.force.as_str(), "Universal" | "Conditional" | "Existential")
                && unique(&self.stated.asserted)
                && self.stated.asserted.iter().all(|leg| unique(leg)),
            "malformed scope",
        )?;
        require(
            matches!(
                self.audit.as_str(),
                "supported"
                    | "contradicted"
                    | "model_maybe"
                    | "empty_domain"
                    | "unassessed"
                    | "unresolved_mark"
                    | "unverified"
            ),
            "invalid audit class",
        )?;
        require(
            self.computed.is_none() || self.template.starts_with("last_use"),
            "computed family",
        )?;
        require(self.segment.is_none() || site == "stroke", "misplaced segment")?;
        let s = &self.support;
        require(
            !s.atoms.is_empty()
                || self.selected.is_empty()
                    && matches!(self.audit.as_str(), "empty_domain" | "unassessed" | "unresolved_mark"),
            "missing partition",
        )?;
        let mut buckets: Vec<_> = s
            .yes
            .iter()
            .chain(&s.no)
            .chain(&s.unknown)
            .chain(&s.maybe)
            .copied()
            .collect();
        buckets.sort_unstable();
        require(buckets.into_iter().eq(0..s.atoms.len()), "atom partition")?;
        require(
            self.selected.iter().all(|&i| i < s.atoms.len()) && unique(&self.selected),
            "selection",
        )?;
        let mut seen = BTreeSet::new();
        for a in &s.atoms {
            require(
                a.obs < obs.len().max(1) && seen.insert((a.obs, &a.guards)) && unique(&a.guards),
                "duplicate or orphan atom",
            )?;
        }
        let mut covered = BTreeSet::new();
        let mut indices = BTreeSet::new();
        for e in &self.evidence {
            let o = obs.get(e.obs).ok_or("orphan evidence")?;
            require(
                covered.insert(e.obs)
                    && !e.atoms.is_empty()
                    && e.at == o.start.label()
                    && e.local == self.subject.binding
                    && e.incoming == o.start.via.map(|(b, i)| format!("bb{b}[{i}]")),
                "evidence binding/cut",
            )?;
            for &i in &e.atoms {
                require(
                    indices.insert(i) && s.atoms.get(i).is_some_and(|a| a.obs == e.obs) && !s.unknown.contains(&i),
                    "invalid evidence atom",
                )?;
            }
        }
        require(
            indices.len() + s.unknown.len() == s.atoms.len(),
            "missing evidence atom",
        )
    }
}
fn unique<T: Ord>(v: &[T]) -> bool {
    v.iter().collect::<BTreeSet<_>>().len() == v.len()
}

#[derive(Default)]
pub struct Run {
    counts: BTreeMap<String, Counts>,
    legacy: usize,
    carriers: usize,
    violations: Vec<(String, u32, usize, usize, String)>,
    ledger: Vec<Value>,
}
#[derive(Default)]
struct Counts {
    tested: usize,
    failed: usize,
    skips: BTreeMap<String, usize>,
}
impl Counts {
    fn merge(&mut self, other: Self) {
        self.tested += other.tested;
        self.failed += other.failed;
        for (k, v) in other.skips {
            *self.skips.entry(k).or_default() += v;
        }
    }
}
pub fn check(name: &str, src: &str, side: &Value, code: &str, timeline: &str) -> Result<Run, String> {
    let mut run = Run::default();
    let cache = std::env::var_os("TEXT_ORACLE_LEDGER").map(|_| holders::cache_key(src).1);
    let bodies = std::cell::OnceCell::new();
    let mut graphs = BTreeMap::new();
    surface::visit(side, [code, timeline], |r| {
        run.carriers += usize::from(r.clause == 0);
        if r.claims.is_empty() {
            run.legacy += 1;
            return Ok(());
        }
        let bodies = bodies
            .get_or_init(|| holders::nll_bodies(src))
            .as_ref()
            .map_err(Clone::clone)?;
        // A folded clause may have multiple producer ids for exactly the
        // same proposition. Keep each physical ledger row, but pin the
        // displayed violation only once for an identical proof.
        let mut displayed = BTreeSet::new();
        let mut transfers = BTreeSet::new();
        // Multiple alternative issues can be absent on exactly the
        // same route to the same lender's release. This disproves one
        // displayed assertion. Keep the individual loans in the ledger.
        let mut bypasses = BTreeSet::new();
        for (c, slot) in r.claims.iter().zip(r.slots.as_deref().unwrap_or_default()) {
            let obs = witness::parse(&c.witness).ok_or_else(|| format!("malformed witness {}", c.witness))?;
            c.validate(&obs, &r.kind)
                .map_err(|e| format!("{} {e} {}", c.id, c.witness))?;
            let st = run.counts.entry(c.template.clone()).or_default();
            let b = bodies.iter().find(|b| b.mir.id == Some(c.body));
            let verdict = if r.range.is_none() {
                Verdict::Skip("unranged")
            } else if !r.qualifier.is_empty() && r.qualifier_range.is_none()
                && !(c.template.starts_with("borrow.") && r.text.starts_with(&format!("{}, ",r.qualifier))) {
                Verdict::Skip("unranged qualifier")
            } else if let Some(b) = b {
                paths::judge(
                    graphs.entry(c.body).or_insert_with(|| paths::Graph::new(b)),
                    c,
                    &obs,
                    &r,
                    &slot.text,
                )
            } else {
                Verdict::Skip("body id")
            };
            let (status, why) = match verdict {
                Verdict::Skip(reason) => {
                    *st.skips.entry(reason.into()).or_default() += 1;
                    ("skip", reason.to_owned())
                }
                Verdict::Pass(proof) => {
                    st.tested += 1;
                    ("pass", proof)
                }
                Verdict::Fail(proof) => {
                    st.tested += 1;
                    st.failed += 1;
                    let row = r.row;
                    let repeated_route = c.template == "borrow.end"
                        && proof.starts_with("issue bypassed:")
                        && proof.rsplit_once(" via ").is_some_and(|(_, path)| {
                            !bypasses.insert((c.body, c.subject.binding, &c.witness, path.to_owned()))
                        });
                    // Two operands can contradict the same folded assertion.
                    // Count one visible violation, retaining both ledger rows.
                    let first = if c.subject.flow.is_some() {
                        transfers.insert(&c.template)
                    } else {
                        c.subject.loan.is_none()
                            || displayed.insert((&c.template, c.subject.loan, c.subject.binding, proof.clone()))
                    };
                    if !repeated_route && first {
                        run.violations.push((
                            c.template.clone(),
                            row,
                            r.ordinal,
                            r.clause,
                            format!(
                                "#{}:{} {} {} {} _{} {proof}",
                                r.ordinal, r.clause, r.qualifier, r.text, c.function, c.subject.binding
                            ),
                        ));
                    }
                    ("fail", proof)
                }
            };
            if let Some(cache) = &cache {
                run.ledger.push(serde_json::json!({"name":name,"target":r.target,"cache":cache,"compiler":b.map(|x|&x.mir.function),"ordinal":r.ordinal,"row":r.row,"clause":r.clause,"id":c.id,"template":c.template,"function":c.function,"subject":c.subject.binding,"flow":c.subject.flow,"loan":c.subject.loan,"issue":c.subject.issue,"origin":c.subject.origin,"range":r.range,"qualifier":r.qualifier,"text":r.text,"old":c.computed.as_ref().map(|v|&v.old),"status":status,"why":why,"witness":c.witness}));
            }
        }
        Ok(())
    })?;
    Ok(run)
}

// The row is a display key only. Pin the physical occurrences as
// well, so fixing one or adding a second failure on a row trips the gate.
type Cause = (&'static str, usize, &'static [usize]);
const RANGE: &str =
    "model limit: opaque Iterator::next admits immediate None for 0..2; retire with a proof of non-emptiness";
#[rustfmt::skip]
const KNOWN_TEXT_FAILURES: &[(&str, &str, u32, Cause)] = &[
    // Stated transfers, awaiting wording repairs. Match the exact
    // displayed occurrence even when several operands share a clause.
    ("arm_binding_value_1327", "flow.return_ref", 66, ("fam-2 alternative lender", 4, &[290])),
    ("arm_ref_binding_passed_on_1327", "flow.passed", 16, ("fam-2 alternative reference argument", 0, &[64])),
    ("bk1_book_pass", "flow.return_ref", 64, ("fam-2 alternative lender", 1, &[230])),
    ("bk1_book_pass", "flow.return_ref", 64, ("fam-2 alternative lender", 3, &[230])),
    ("borrow_through_chain_1266", "flow.returned", 6, ("fam-2 return reborrow", 0, &[33])),
    ("borrow_through_chain_1266", "flow.returned", 13, ("fam-2 return reborrow", 0, &[32])),
    ("cond_holder_local_ref_1475", "flow.stored", 27, ("fam-2 payload reborrow", 0, &[801])),
    ("ctor_cond_ref_value_1472", "flow.stored", 59, ("fam-2 payload reborrow", 0, &[646])),
    ("exit_maybe_moved_1194", "flow.returned", 25, ("fam-2 success payload", 0, &[596])),
    ("fx5_try_in_heads", "flow.returned", 9, ("fam-2 success payload", 0, &[116])),
    ("get_mut_write_861", "flow.returned", 22, ("fam-2 projected destination", 0, &[116])),
    ("issue_1909_review_closure", "flow.called", 22, ("fam-2 call bypassed", 2, &[49])),
    ("issue_1909_review_closure", "flow.returned", 15, ("fam-2 wrapped return", 1, &[70])),
    ("issue_1909_review_closure", "flow.returned", 24, ("fam-2 wrapped return", 1, &[84])),
    ("known_bugs/1625_repoint_live_reborrow", "flow.returned", 21, ("fam-2 return reborrow", 0, &[48])),
    ("known_bugs/1627_closure_captures_review", "flow.returned", 20, ("fam-2 return reborrow", 0, &[35])),
    ("known_bugs/1699_try_projected_place", "flow.copied", 44, ("fam-2 projected copy", 0, &[335])),
    ("known_bugs/1823_shared_ref_of_mut_siblings", "flow.passed", 67, ("fam-2 shared argument", 0, &[721])),
    ("known_bugs/1823_shared_ref_of_mut_siblings", "flow.passed", 142, ("fam-2 shared argument", 0, &[740])),
    ("move_evaluation_review", "flow.called", 50, ("fam-2 call bypassed", 2, &[85])),
    ("move_evaluation_review", "flow.moved", 8, ("fam-2 aggregate argument", 1, &[99])),
    ("nested_fields_params_patterns", "flow.passed", 51, ("fam-2 aggregate argument", 0, &[144])),
    ("nrfix2_operator_calls", "flow.passed", 34, ("fam-2 aggregate argument", 0, &[249])),
    ("one_line_arm_rows_1187", "flow.moved", 28, ("fam-2 alternative tuple source", 1, &[134, 135, 136, 137])),
    ("or_pattern_join_review", "flow.moved", 15, ("fam-2 alternative tuple source", 1, &[58, 61])),
    ("or_pattern_join_review", "flow.moved", 15, ("fam-2 alternative tuple source", 2, &[58, 61])),
    ("or_pattern_join_review", "flow.moved", 37, ("fam-2 alternative tuple source", 1, &[227, 242])),
    ("p4_iterator_review", "flow.write", 24, ("fam-2 fresh iterator contents", 0, &[294])),
    ("p4_iterator_storage", "flow.iterator", 14, ("fam-2 fresh iterator contents", 0, &[164])),
    ("p4_note_review", "flow.write", 48, ("fam-2 guard dereference", 2, &[208])),
    ("p4_reference_segments", "flow.write", 46, ("fam-2 reassigned lender", 0, &[645])),
    ("place_without_column", "flow.returned", 17, ("fam-2 projected destination", 0, &[28])),
    ("rv3_closure_review", "flow.called", 28, ("fam-2 call bypassed", 2, &[228])),
    ("rv3_issues/1633_mut_ref_coerced_shared_array", "flow.copied", 6, ("fam-2 projected copy", 0, &[40])),
    ("rv3_issues/1688_field_mut_ref_coerced_shared_array", "flow.copied", 7, ("fam-2 projected copy", 0, &[29])),
    ("rv3_issues/1701_move_ref_into_closure_arg", "flow.returned", 3, ("fam-2 return reborrow", 0, &[11])),
    ("rv3_iterator_item_1972", "flow.write", 83, ("fam-2 Result payload", 1, &[433])),
    ("shapes/str8_loop_repoint_bottom_read_top", "flow.returned", 28, ("fam-2 return reborrow", 0, &[229])),
    ("shared_ref_holding_mut_loan_1122", "flow.returned", 68, ("fam-2 return reborrow", 0, &[135])),
    ("try_after_fnonce_call_1136", "flow.returned", 25, ("fam-2 wrapped return", 1, &[125])),
    ("try_reassign_1151", "flow.returned", 20, ("fam-2 success payload", 0, &[88])),
    ("unwind_paths_1884", "flow.capture", 37, ("fam-2 wrapper argument", 0, &[211])),
    ("vfix6_exit_drop_after_short_circuit", "flow.returned", 41, ("fam-2 short circuit", 1, &[115])),
    // #61 has a modeled positive witness via bb13 -> bb15 (panic)
    // before bb16 tests cfg!(debug_assertions). The intraprocedural
    // model cannot prove compare_strings(r1, r2) always returns true.
    (
        "assert_macro_args_817",
        "last_use.one",
        10,
        (
            "fam-1: bb17 packs _60 on both continuations with debug assertions enabled",
            0,
            &[68],
        ),
    ),
    ("issue_1909_range_init", "owns", 6, (RANGE, 0, &[5])),
    ("known_bugs/1587_loop_two_conditionals", "owns", 8, (RANGE, 0, &[29])),
    (
        "known_bugs/1587_loop_two_conditionals",
        "owns",
        9,
        (RANGE, 0, &[32, 33, 34, 35]),
    ),
    ("known_bugs/1587_loop_two_conditionals", "owns", 11, (RANGE, 0, &[30])),
    (
        "known_bugs/1587_loop_two_conditionals",
        "owns",
        12,
        (RANGE, 0, &[46, 47, 48, 49]),
    ),
    (
        "known_bugs/1587_loop_two_conditionals",
        "owns",
        14,
        (RANGE, 0, &[58, 59, 62, 63]),
    ),
    ("known_bugs/1587_loop_two_conditionals", "owns", 15, (RANGE, 0, &[31])),
    ("loop_maybe_init_in_arm_1495", "owns", 10, (RANGE, 0, &[25, 28])),
    ("loop_maybe_init_in_arm_1495", "owns", 22, (RANGE, 0, &[50, 53])),
    ("loop_maybe_init_in_arm_1495", "owns", 25, (RANGE, 0, &[41])),
    ("loop_maybe_init_nested_assign_1514", "owns", 9, (RANGE, 0, &[48])),
    (
        "loop_maybe_init_nested_assign_1514",
        "owns",
        10,
        (RANGE, 0, &[50, 51, 55, 56]),
    ),
    (
        "loop_maybe_init_nested_assign_1514",
        "owns",
        12,
        (RANGE, 0, &[62, 63, 66, 67]),
    ),
    ("loop_maybe_init_nested_assign_1514", "owns", 13, (RANGE, 0, &[49])),
    ("loop_maybe_init_nested_assign_1514", "owns", 21, (RANGE, 0, &[126])),
    (
        "loop_maybe_init_nested_assign_1514",
        "owns",
        22,
        (RANGE, 0, &[128, 129, 130, 131, 138, 139, 144, 145]),
    ),
    (
        "loop_maybe_init_nested_assign_1514",
        "owns",
        26,
        (RANGE, 0, &[141, 147]),
    ),
    (
        "loop_maybe_init_nested_assign_1514",
        "owns",
        27,
        (RANGE, 0, &[142, 143, 148, 149]),
    ),
    // The now-resolved join at bb31 includes bb15 on n != 0.
    // Immediate None at bb6 bypasses the assignment to t in the loop.
    ("loop_maybe_init_nested_assign_1514", "owns", 28, (RANGE, 0, &[127])),
    (
        "rv3_issues/1704_fnonce_field_and_arg_reassign",
        "moved.unusable",
        7,
        ("fam-2: replacement is usable after the call", 1, &[9]),
    ),
];

type Key = (String, String, u32, usize, usize);
fn reconcile(names: &[String], mut found: Vec<Key>) -> Result<(), String> {
    verify_list(names, &mut found, KNOWN_TEXT_FAILURES)
}

fn verify_list(names: &[String], found: &mut Vec<Key>, known: &[(&str, &str, u32, Cause)]) -> Result<(), String> {
    let mut expected = vec![];
    let mut seen = BTreeSet::new();
    for &(n, t, row, (cause, clause, ordinals)) in known {
        require(
            !cause.is_empty() && !ordinals.is_empty() && unique(ordinals) && ordinals.iter().all(|&i| seen.insert((n, t, row, i, clause))),
            "duplicate or invalid known entry",
        )?;
        if std::env::var("RV_INVARIANTS_ONLY").is_ok_and(|only| {
            !only
                .split(',')
                .any(|prefix| !prefix.is_empty() && n.starts_with(prefix))
        }) {
            continue;
        }
        require(
            names.iter().any(|name| name == n),
            &format!("untested known fixture {n}"),
        )?;
        expected.extend(ordinals.iter().map(|&i| (n.to_string(), t.to_string(), row, i, clause)));
    }
    expected.sort();
    found.sort();
    if *found != expected {
        let new: Vec<_> = found.iter().filter(|v| !expected.contains(v)).collect();
        let gone: Vec<_> = expected.iter().filter(|v| !found.contains(v)).collect();
        return Err(format!(
            "KNOWN_TEXT_FAILURES: new {new:?}, gone or untested {gone:?}, duplicate occurrences {}",
            !unique(&found)
        ));
    }
    Ok(())
}

pub fn report(names: &[String], runs: Vec<Result<Run, String>>) {
    use std::io::Write;
    let mut log =
        std::env::var_os("TEXT_ORACLE_LEDGER").map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
    let mut total = Run::default();
    let mut errors = vec![];
    let mut found = vec![];
    for (name, result) in names.iter().zip(runs) {
        let r = match result {
            Ok(r) => r,
            Err(e) => {
                errors.push(format!("{name} {e}"));
                continue;
            }
        };
        total.legacy += r.legacy;
        total.carriers += r.carriers;
        for (template, counts) in r.counts {
            total.counts.entry(template).or_default().merge(counts);
        }
        for (template, row, ordinal, clause, reason) in r.violations {
            eprintln!("TEXT\t{name}\t{template}\t{row}\t{reason}");
            found.push((name.clone(), template, row, ordinal, clause));
        }
        if let Some(log) = log.as_mut() {
            for v in r.ledger {
                writeln!(log, "{v}").unwrap();
            }
        }
    }
    let mut tested = 0;
    let mut displayed = 0;
    let mut failures = 0;
    for (template, s) in total.counts {
        let skipped: usize = s.skips.values().sum();
        eprintln!(
            "text {template}: tested {} skipped {skipped} violations {} {:?}",
            s.tested, s.failed, s.skips
        );
        tested += s.tested;
        displayed += s.tested + skipped;
        failures += s.failed;
    }
    eprintln!("text oracle: {}/{} programs, {} carriers, {} unbound records, {tested}/{displayed} claims tested, {failures} violations",names.len()-errors.len(),names.len(),total.carriers,total.legacy);
    assert!(errors.is_empty(), "sidecar or render errors: {errors:#?}");
    assert!(tested > 0, "no real claims tested");
    reconcile(names, found).unwrap();
}

pub mod pins;
