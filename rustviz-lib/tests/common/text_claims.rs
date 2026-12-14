//! Test-only v1 text oracle. The producer supplies propositions, never
//! truth. All paths, operands, definitions and uses come from rustc.
//! TEXT_ORACLE_LEDGER=/path writes a physical claim ledger as JSON lines.

mod fam2a;
mod fam2b;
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
                    if !repeated_route && (c.subject.loan.is_none()
                        || displayed.insert((&c.template, c.subject.loan, c.subject.binding, proof.clone()))) {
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
                run.ledger.push(serde_json::json!({"name":name,"cache":cache,"compiler":b.map(|x|&x.mir.function),"ordinal":r.ordinal,"row":r.row,"clause":r.clause,"id":c.id,"template":c.template,"function":c.function,"subject":c.subject.binding,"loan":c.subject.loan,"issue":c.subject.issue,"origin":c.subject.origin,"range":r.range,"qualifier":r.qualifier,"text":r.text,"old":c.computed.as_ref().map(|v|&v.old),"status":status,"why":why,"witness":c.witness}));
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
const OTHER: &str = "fam-1: named alternatives hold different loans";
const SHARED: &str = "fam-1: holder carries a shared reborrow of the mutable loan";
const SIBLING: &str = "fam-1: displayed pattern allows another continuation that still uses the loan";
const BYPASS: &str = "fam-1: named borrow ends even on a path that never issued it";
const LENDER: &str = "fam-1: the reaching value holds a different borrow";
const ALIAS: &str = "fam-1: a rooted loan is used after the claimed last use";
const REBORROW: &str = "fam-1: reborrow assigned back to the slot with a continuing region";
const LATER: &str = "fam-1: the holder is read again within the loan region";
const REPOINT: &str = "fam-1: the holder was retargeted before the claimed continuation";
const ARM: &str = "fam-1: the named holder takes another loan on an asserted arm";
const CAPTURE_SHARED: &str = "fam-1: closure captures a shared reborrow, not a mutable one";
const CALL_PENDING: &str = "fam-1: the reborrowed argument has yet to reach the call";
const EARLY_ISSUE: &str = "fam-1: claimed release precedes the issue on the incoming edge";
const OVERWRITE: &str = "model limit: argument evaluation overwrites the holder after reserving the receiver";
const CHAIN: &str = "fam-1: failure of an earlier condition bypasses the later binding";
const PROJECTION: &str = "fam-1: the matching alternative borrows a different projection";
const REACHED_LITERAL: &str = "model limit: string length on the literal forces the other branch";
const ALWAYS_SOME: &str = "model limit: the tested option is always Some";
#[rustfmt::skip]
const KNOWN_TEXT_FAILURES: &[(&str, &str, u32, Cause)] = &[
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
    // fam-1. Each row records physical timeline ordinals for one clause.
    ("aggregate_alias_1657", "last_use.path", 20, (ALIAS, 0, &[53])),
    ("aggregate_operand_loans_1657", "borrow.end", 27, (BYPASS, 0, &[437])),
    ("aggregate_operand_loans_1657", "borrow.end", 58, (BYPASS, 0, &[459, 460])),
    ("aggregate_operand_loans_1657", "last_use.path", 85, (ALIAS, 1, &[649])),
    ("arm_binding_value_1327", "borrow.end", 27, (BYPASS, 0, &[154])),
    ("arm_binding_value_1327", "borrow.end", 35, (BYPASS, 0, &[161])),
    ("arm_binding_value_1327", "borrow.end", 49, (LENDER, 0, &[172, 173])),
    ("arm_binding_value_1327", "borrow.end", 57, (BYPASS, 0, &[325])),
    ("arm_ref_binding_value_1327", "borrow.end", 12, (BYPASS, 0, &[129])),
    ("arm_ref_binding_value_1327", "borrow.end", 20, (BYPASS, 0, &[136])),
    ("arm_ref_handoff_1333", "borrow.end", 26, (LENDER, 0, &[98, 99])),
    ("assign_branch_holder_1455", "borrow.end", 20, (LENDER, 0, &[241])),
    ("assign_branch_reborrow_holder_1482", "borrow.end", 45, (BYPASS, 0, &[800, 801])),
    ("assign_branch_reborrow_holder_1482", "borrow.end", 84, (BYPASS, 0, &[824, 825])),
    ("assign_branch_reborrow_holder_1482", "borrow.end", 104, (BYPASS, 0, &[1191, 1210])),
    ("assign_branch_reborrow_holder_1482", "borrow.end", 104, (BYPASS, 4, &[1191])),
    ("assign_branch_reborrow_holder_1482", "borrow.end", 104, (BYPASS, 5, &[1210])),
    ("assign_branch_reborrow_holder_1482", "borrow.end", 129, (BYPASS, 0, &[846, 847])),
    ("assign_branch_split_1463", "borrow.end", 22, (LENDER, 0, &[295])),
    ("assign_branch_split_1463", "borrow.end", 33, (LENDER, 0, &[293])),
    ("assign_branch_split_1463", "borrow.end", 43, (LENDER, 0, &[362])),
    ("assign_branch_struct_fields_1483", "borrow.end", 37, (LENDER, 1, &[879])),
    ("assign_branch_struct_fields_1483", "borrow.end", 37, (LENDER, 2, &[827])),
    ("assign_branch_struct_fields_1483", "borrow.end", 37, (LENDER, 4, &[827])),
    ("assign_branch_struct_fields_1483", "borrow.end", 52, (BYPASS, 0, &[912])),
    ("assign_branch_struct_fields_1483", "borrow.end", 52, (BYPASS, 1, &[685, 690])),
    ("assign_branch_struct_fields_1483", "borrow.end", 52, (LENDER, 1, &[946])),
    ("assign_branch_struct_fields_1483", "borrow.end", 52, (LENDER, 2, &[912])),
    ("assign_branch_struct_fields_1483", "borrow.end", 52, (BYPASS, 3, &[912])),
    ("assign_branch_struct_fields_1483", "borrow.end", 52, (LENDER, 4, &[912])),
    ("assign_branch_struct_fields_1483", "borrow.end", 99, (BYPASS, 1, &[729])),
    ("assign_branch_struct_fields_1483", "borrow.end", 99, (BYPASS, 3, &[988])),
    ("assign_branch_struct_fields_1483", "borrow.end", 99, (BYPASS, 4, &[988])),
    ("assign_branch_struct_fields_1483", "borrow.end", 118, (BYPASS, 0, &[1067])),
    ("assign_branch_struct_fields_1483", "borrow.end", 118, (LENDER, 0, &[1072, 1073])),
    ("assign_branch_struct_fields_1483", "borrow.end", 118, (BYPASS, 6, &[1067])),
    ("borrow_end_nll", "borrow.end", 45, (LENDER, 2, &[164])),
    ("boxed_closure_borrow_1104", "last_use.path", 21, (ALIAS, 0, &[100])),
    ("branch_call_ref_match", "borrow.end", 11, (BYPASS, 0, &[125])),
    ("branch_dead_loan_move_1178", "borrow.end", 14, (LENDER, 0, &[135])),
    ("branch_dead_loan_move_1178", "borrow.end", 24, (LENDER, 0, &[143])),
    ("branch_destructure_lenders_1405", "borrow.end", 12, (BYPASS, 0, &[271])),
    ("branch_destructure_lenders_1405", "borrow.end", 17, (BYPASS, 0, &[272, 273])),
    ("branch_destructure_lenders_1405", "borrow.end", 26, (BYPASS, 0, &[277])),
    ("branch_destructure_lenders_1405", "borrow.end", 33, (BYPASS, 0, &[278, 279])),
    ("branch_destructure_lenders_1405", "borrow.end", 38, (BYPASS, 0, &[274, 275])),
    ("branch_extended_temp_1397", "borrow.end", 31, (BYPASS, 0, &[1624])),
    ("branch_extended_temp_1397", "borrow.end", 43, (BYPASS, 0, &[1631])),
    ("branch_extended_temp_1397", "borrow.end", 52, (BYPASS, 0, &[1637])),
    ("branch_extended_temp_1397", "borrow.end", 63, (BYPASS, 0, &[1644])),
    ("branch_extended_temp_1397", "borrow.end", 82, (BYPASS, 0, &[1652])),
    ("branch_extended_temp_1397", "borrow.end", 92, (BYPASS, 0, &[2215])),
    ("branch_extended_temp_1397", "borrow.end", 106, (BYPASS, 0, &[1665])),
    ("branch_extended_temp_1397", "borrow.end", 127, (BYPASS, 0, &[1676])),
    ("branch_extended_temp_1397", "borrow.end", 137, (BYPASS, 0, &[1682])),
    ("branch_extended_temp_1397", "borrow.end", 149, (BYPASS, 0, &[1691])),
    ("branch_extended_temp_1397", "borrow.end", 159, (BYPASS, 0, &[1696])),
    ("branch_extended_temp_1397", "borrow.end", 170, (BYPASS, 0, &[1702])),
    ("branch_extended_temp_1397", "borrow.end", 181, (BYPASS, 0, &[1708])),
    ("branch_extended_temp_1397", "borrow.end", 196, (BYPASS, 0, &[1715])),
    ("branch_extended_temp_1397", "borrow.end", 216, (BYPASS, 0, &[1723])),
    ("branch_holder_1435", "borrow.end", 28, (LENDER, 0, &[813, 814])),
    ("branch_holder_1435", "borrow.end", 49, (LENDER, 0, &[825, 826])),
    ("branch_holder_1435", "borrow.end", 62, (LENDER, 0, &[830, 831])),
    ("branch_holder_1435", "borrow.end", 73, (LENDER, 0, &[836, 837])),
    ("branch_holder_lenders_1404", "borrow.end", 14, (LENDER, 0, &[741])),
    ("branch_holder_lenders_1404", "borrow.end", 28, (LENDER, 0, &[737])),
    ("branch_holder_lenders_1404", "borrow.end", 36, (BYPASS, 0, &[978])),
    ("branch_holder_lenders_1404", "borrow.end", 41, (BYPASS, 0, &[738, 739])),
    ("branch_holder_lenders_1404", "borrow.end", 53, (LENDER, 0, &[746, 747])),
    ("branch_holder_lenders_1404", "borrow.end", 59, (BYPASS, 0, &[742, 743])),
    ("branch_local_ref_value_1453", "borrow.end", 20, (LENDER, 0, &[646])),
    ("branch_local_ref_value_1453", "borrow.end", 30, (LENDER, 0, &[642])),
    ("branch_local_ref_value_1453", "borrow.end", 43, (LENDER, 0, &[638])),
    ("branch_local_ref_value_1453", "borrow.end", 53, (LENDER, 0, &[640])),
    ("branch_local_ref_value_1453", "borrow.end", 64, (LENDER, 0, &[644])),
    ("branch_mut_lend_move_1132", "borrow.end", 13, (LENDER, 0, &[255])),
    ("branch_mut_lend_move_1132", "borrow.end", 24, (LENDER, 0, &[263])),
    ("branch_mut_lend_move_1132", "borrow.end", 35, (LENDER, 0, &[272])),
    ("branch_ref_if_addr", "borrow.end", 5, (LENDER, 0, &[16])),
    ("closure_capture_through_ref", "borrow.end", 14, (SHARED, 0, &[60])),
    ("closure_field_capture_through_ref_1093", "last_use.path", 21, (ALIAS, 0, &[55])),
    ("closure_field_capture_through_ref_1093", "last_use.path", 30, (ALIAS, 0, &[64])),
    ("closure_field_capture_through_ref_1093", "last_use.path", 43, (ALIAS, 0, &[85])),
    ("cond_holder_local_ref_1475", "borrow.end", 18, (BYPASS, 0, &[715])),
    ("cond_holder_local_ref_1475", "borrow.end", 66, (BYPASS, 0, &[722, 723])),
    ("cond_holder_moved_1464", "borrow.end", 15, (BYPASS, 0, &[418, 419])),
    ("copy_write_contract_1966", "borrow.stops", 28, (REPOINT, 4, &[102])),
    ("crfix2_strlit_arm_ref", "borrow.origin", 4, ("model limit: literal a cannot take wildcard after as_str equality", 5, &[11])),
    ("crfix2_strlit_arm_ref", "borrow.origin", 4, (ARM, 6, &[11])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 17, (LENDER, 0, &[222])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 27, (LENDER, 0, &[227])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 37, (LENDER, 0, &[232])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 47, (BYPASS, 0, &[237])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 71, (BYPASS, 0, &[246, 247])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 81, (LENDER, 0, &[492])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 89, (LENDER, 0, &[524])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 99, (LENDER, 0, &[547])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 107, (LENDER, 0, &[579])),
    ("ctor_cond_assign_holder_1470", "borrow.end", 117, (BYPASS, 0, &[602])),
    ("ctor_cond_holder_1457", "borrow.end", 10, (LENDER, 0, &[176])),
    ("ctor_cond_holder_1457", "borrow.end", 21, (BYPASS, 0, &[179, 180])),
    ("ctor_cond_ref_value_1472", "borrow.end", 21, (LENDER, 0, &[518])),
    ("ctor_cond_ref_value_1472", "borrow.end", 47, (LENDER, 0, &[531])),
    ("ctor_cond_ref_value_1472", "borrow.end", 61, (LENDER, 0, &[538])),
    ("ctor_cond_ref_value_1472", "borrow.end", 78, (LENDER, 0, &[545])),
    // The MIR switch admits both outcomes of the opaque len() call.
    ("ctor_cond_ref_value_1472", "borrow.end", 94, ("model limit: hi has length 2, so q always gets s2", 0, &[552])),
    ("dead_loan_write_796", "borrow.end", 47, (LENDER, 0, &[445])),
    ("dead_loan_write_796", "borrow.end", 79, (LENDER, 0, &[453, 455])),
    ("destructure_cond_struct_1471", "borrow.end", 17, (BYPASS, 0, &[228, 229])),
    ("destructure_cond_struct_1471", "borrow.end", 29, (BYPASS, 0, &[235, 236])),
    ("destructure_cond_struct_1471", "borrow.end", 40, (BYPASS, 0, &[242, 243])),
    ("destructure_cond_struct_1471", "borrow.end", 54, (BYPASS, 0, &[250, 251])),
    ("destructure_cond_struct_1471", "borrow.end", 66, (BYPASS, 0, &[257, 258])),
    ("destructure_cond_struct_1471", "borrow.end", 78, (BYPASS, 0, &[264, 265])),
    ("edition2024/chain_assigns_call_ref_1068", "borrow.end", 26, (BYPASS, 0, &[348])),
    ("edition2024/chain_assigns_call_ref_1068", "borrow.end", 37, (LENDER, 0, &[357])),
    ("edition2024/chain_assigns_ref_lenders_1068", "borrow.end", 29, (BYPASS, 0, &[344, 345])),
    ("edition2024/dead_else_review_1873", "borrow.end", 24, (LENDER, 0, &[326, 327])),
    ("edition2024/dead_else_review_1873", "borrow.end", 34, (LENDER, 0, &[336, 337])),
    ("edition2024/fork_edge_places_1884", "borrow.end", 53, (LENDER, 0, &[611])),
    ("edition2024/fork_edge_places_1884", "borrow.end", 53, (LENDER, 1, &[611])),
    ("edition2024/fork_edge_places_1884", "borrow.end", 53, (LENDER, 2, &[611])),
    ("edition2024/if_let_chain_else_try", "borrow.end", 15, (SIBLING, 2, &[110])),
    ("edition2024/if_let_chain_else_try", "borrow.last_holder", 15, (SIBLING, 4, &[110])),
    ("else_if_join_1294", "borrow.end", 27, (LENDER, 0, &[958, 959])),
    ("else_if_join_1294", "borrow.end", 43, (LENDER, 0, &[966])),
    ("exit_maybe_init_1436", "borrow.end", 109, (BYPASS, 0, &[350])),
    ("exit_maybe_init_1436", "borrow.end", 118, (BYPASS, 0, &[358])),
    ("extended_temp_block_branch_1383", "borrow.end", 10, (BYPASS, 0, &[220])),
    ("extended_temp_block_branch_1383", "borrow.end", 43, (BYPASS, 0, &[233])),
    ("extended_temp_block_branch_1383", "borrow.end", 53, (BYPASS, 0, &[239])),
    ("field_arms_lenders_assign_1402", "borrow.end", 63, (BYPASS, 1, &[513])),
    ("field_arms_lenders_siblings_1402", "borrow.end", 42, (LENDER, 0, &[740, 741])),
    ("field_arms_lenders_siblings_1402", "borrow.end", 50, (LENDER, 0, &[758, 759])),
    ("field_borrow_through_ref_1073", "last_use.path", 30, (ALIAS, 0, &[111])),
    ("field_borrow_through_ref_1073", "last_use.path", 35, (ALIAS, 0, &[121])),
    ("field_borrow_through_ref_1073", "last_use.path", 41, (ALIAS, 0, &[129])),
    ("field_two_lenders_arms_1354", "borrow.end", 28, ("model limit: len() of hi cannot take the zero arm", 0, &[383])),
    ("field_two_lenders_arms_1354", "borrow.end", 28, (LENDER, 0, &[384])),
    ("field_value_borrow_find_closure_1100", "last_use.path", 20, (ALIAS, 0, &[66])),
    ("field_value_borrow_find_closure_1100", "last_use.path", 27, (ALIAS, 0, &[75])),
    ("field_value_borrow_find_closure_1100", "last_use.path", 33, (ALIAS, 0, &[87])),
    ("field_value_borrow_find_closure_1100", "last_use.path", 42, (ALIAS, 0, &[97])),
    ("fork_release_marks_1884", "borrow.end", 42, (LENDER, 0, &[487, 488])),
    ("guard_arm_pairing_row_1441", "borrow.end", 25, (BYPASS, 0, &[318])),
    ("holder_occupancy_q_occ", "borrow.end", 16, (LENDER, 2, &[114])),
    ("holder_occupancy_q_occ", "borrow.end", 16, (LENDER, 9, &[114])),
    ("joined_call_histories_1884", "borrow.end", 26, (BYPASS, 0, &[294])),
    ("known_bugs/1132_mut_borrow_vs_drop_arms", "borrow.end", 12, (LENDER, 0, &[76])),
    ("known_bugs/1580_repoint_later_use", "borrow.end", 76, (LENDER, 0, &[1016])),
    ("known_bugs/1662_arm_loan_kinds", "borrow.end", 35, (BYPASS, 0, &[290])),
    ("known_bugs/1662_arm_loan_kinds", "borrow.end", 35, (LENDER, 4, &[373])),
    ("known_bugs/1689_kept_field_loans", "borrow.end", 102, (BYPASS, 0, &[409, 410])),
    ("known_bugs/1750_chain_mixed", "borrow.end", 11, (BYPASS, 0, &[127])),
    ("known_bugs/1750_mixed_arm_holder", "borrow.end", 7, (BYPASS, 2, &[161])),
    ("known_bugs/1750_mixed_arm_holder", "borrow.end", 19, (BYPASS, 0, &[142])),
    ("known_bugs/1750_mixed_arm_holder", "borrow.end", 27, (BYPASS, 0, &[145])),
    ("known_bugs/1823_shared_ref_of_mut_hedge", "borrow.end", 31, (LENDER, 0, &[198])),
    ("known_bugs/1823_shared_ref_of_mut_hedge", "borrow.end", 62, (LENDER, 0, &[230, 231])),
    ("known_bugs/1823_shared_ref_of_mut_kinds", "borrow.end", 53, (LENDER, 0, &[142])),
    ("known_bugs/1823_shared_ref_of_mut_kinds", "borrow.end", 53, (LENDER, 4, &[222])),
    ("known_bugs/1823_shared_ref_of_mut_siblings", "borrow.end", 98, (BYPASS, 0, &[402, 403])),
    ("known_bugs/1823_shared_ref_of_mut_siblings", "borrow.end", 98, (LENDER, 4, &[585])),
    ("known_bugs/1823_shared_ref_of_mut_siblings", "borrow.end", 109, (BYPASS, 0, &[421])),
    ("known_bugs/1823_shared_ref_of_mut_siblings", "borrow.end", 109, (LENDER, 4, &[609])),
    ("known_bugs/1823_shared_ref_of_mut_siblings", "borrow.end", 109, (LENDER, 6, &[609])),
    ("known_bugs/1823_shared_ref_of_mut_siblings", "borrow.end", 122, (LENDER, 0, &[424])),
    ("labeled_block_value_1134", "borrow.end", 53, (LENDER, 0, &[190, 191])),
    ("let_ref_arms_1069", "borrow.end", 11, (LENDER, 0, &[502])),
    ("let_ref_arms_1069", "borrow.end", 26, (LENDER, 0, &[508, 509])),
    ("let_ref_arms_1069", "borrow.end", 40, (LENDER, 0, &[517, 518, 519])),
    ("match_guard_assigns_ref_603", "borrow.end", 11, (LENDER, 4, &[293])),
    ("mut_lend_move_join_1297", "borrow.end", 18, (LENDER, 0, &[423])),
    ("mut_lend_move_join_1297", "borrow.end", 33, (LENDER, 0, &[431])),
    ("mut_lend_move_join_1297", "borrow.end", 43, (LENDER, 0, &[439])),
    ("mut_lend_move_join_1297", "borrow.end", 56, (LENDER, 0, &[448])),
    ("mut_ref_to_shared_temp_1131", "borrow.end", 11, (LENDER, 4, &[37])),
    ("one_line_arm_overlap_1264", "borrow.end", 15, (LENDER, 0, &[182, 183])),
    ("one_line_arm_overlap_1264", "borrow.end", 20, (LENDER, 0, &[189, 190])),
    ("one_line_arm_overlap_1264", "borrow.end", 35, (LENDER, 0, &[209, 210])),
    ("one_line_arms_review_1871", "borrow.end", 21, (BYPASS, 0, &[144, 145])),
    ("one_line_nested_fork_1278", "borrow.end", 18, (LENDER, 0, &[236, 237, 238])),
    ("one_line_nested_fork_1278", "borrow.end", 23, (LENDER, 0, &[247, 248, 249])),
    ("oneline_if_repoint_1188", "borrow.end", 26, (LENDER, 0, &[171])),
    ("p4_note_review", "borrow.end", 98, (BYPASS, 0, &[160])),
    ("p4_owner_segments", "borrow.end", 23, (LENDER, 0, &[136, 137])),
    ("p4_owner_segments_review", "borrow.end", 81, (BYPASS, 0, &[388])),
    ("p4_reference_segments", "last_use.path", 60, (ALIAS, 0, &[671])),
    ("p4_reference_segments", "last_use.path", 102, (ALIAS, 0, &[728])),
    ("p4_result_loans", "borrow.end", 32, (BYPASS, 8, &[197])),
    ("p4_write_loan", "borrow.end", 10, (LENDER, 0, &[75])),
    ("reassign_co_lender_shared_1493", "borrow.end", 25, (LENDER, 1, &[226])),
    ("reassign_lender_read_1492", "borrow.end", 54, (LENDER, 0, &[513])),
    ("reassign_lender_read_1492", "borrow.end", 54, (LENDER, 1, &[513])),
    ("reborrow_outlives_repoint_1182", "borrow.end", 62, (LENDER, 0, &[189])),
    ("ref_column_styles_1860", "borrow.end", 37, (LENDER, 0, &[154])),
    ("ref_reassigned_other_ref_dead_1439", "borrow.end", 109, (LENDER, 0, &[716])),
    ("reference_arm_privileges_1962", "last_use.path", 64, (ALIAS, 0, &[527])),
    ("repoint_chain_one_return_1479", "borrow.end", 19, (LENDER, 0, &[925, 926])),
    ("repoint_chain_one_return_1479", "borrow.end", 36, (LENDER, 0, &[934, 935])),
    ("repoint_chain_one_return_1479", "borrow.end", 53, (LENDER, 0, &[938, 939])),
    ("repoint_chain_one_return_1479", "borrow.end", 72, (LENDER, 0, &[944, 945])),
    ("repoint_ref_cond_call_loan_1557", "borrow.end", 30, (LENDER, 0, &[432])),
    ("repoint_ref_cond_call_loan_1557", "borrow.end", 30, (LENDER, 1, &[432])),
    ("repoint_ref_cond_call_loan_1557", "borrow.end", 44, (LENDER, 0, &[452])),
    ("repoint_review", "borrow.end", 74, (LENDER, 1, &[396])),
    ("rv3_1916_drop_holder_merge", "borrow.end", 12, (LENDER, 0, &[164])),
    ("rv3_1916_drop_holder_merge", "borrow.end", 12, (LENDER, 2, &[168])),
    ("rv3_1916_drop_holder_one_line", "borrow.end", 9, (LENDER, 0, &[55])),
    ("rv3_1916_drop_holder_one_line", "borrow.end", 9, (LENDER, 2, &[58])),
    ("rv3_1916_drop_holder_short_circuit_release", "borrow.end", 12, (LENDER, 0, &[226, 229])),
    ("rv3_1935_field_alternatives", "borrow.end", 9, (BYPASS, 0, &[98])),
    ("rv3_1935_field_alternatives", "borrow.end", 10, (BYPASS, 0, &[149, 205])),
    ("rv3_facts_holds", "borrow.end", 13, (LENDER, 0, &[160, 161])),
    ("rv3_facts_holds", "borrow.end", 26, (LENDER, 0, &[168])),
    ("rv3_facts_review_1833", "borrow.end", 105, (LENDER, 0, &[323, 324])),
    ("rv3_facts_review_1833", "borrow.end", 209, (LENDER, 0, &[362])),
    ("rv3_issues/1665_branch_downgrade_in_some", "borrow.end", 6, (BYPASS, 0, &[22, 23])),
    ("rv3_issues/1665_branch_downgrade_in_some", "borrow.end", 6, (LENDER, 4, &[37])),
    ("rv3_issues/1675_repoint_in_arm", "borrow.end", 9, (LENDER, 0, &[75])),
    ("rv3_issues/1747_holder_overwritten_if", "borrow.end", 9, (LENDER, 0, &[140])),
    ("rv3_issues/1747_holder_overwritten_loop", "borrow.end", 9, (LENDER, 0, &[55])),
    ("rv3_issues/1750_if_arms_mixed_kinds", "borrow.end", 6, (BYPASS, 2, &[33])),
    ("rv3_issues/1817_repoint_one_arm_then_read", "borrow.end", 5, (LENDER, 0, &[21])),
    ("rv3_issues/1823_branch_mixed_kinds", "borrow.end", 6, (LENDER, 0, &[24])),
    ("rv3_issues/1823_branch_mixed_kinds", "borrow.end", 6, (LENDER, 4, &[41])),
    ("rv3_issues/1865_match_arm_assignment", "borrow.end", 10, (LENDER, 0, &[143])),
    ("rv3_m0_value_identity", "borrow.end", 35, (LENDER, 0, &[116, 117])),
    ("rv3_m0_value_identity", "borrow.end", 37, (BYPASS, 0, &[118])),
    ("rv3_m0_value_identity", "borrow.end", 37, (LENDER, 0, &[119])),
    ("rv3_part_loan_titles", "borrow.end", 20, (BYPASS, 0, &[90])),
    ("rv3_part_loan_titles", "borrow.end", 28, (BYPASS, 4, &[142])),
    ("rv3_part_loan_titles", "borrow.end", 80, (BYPASS, 0, &[119, 120])),
    ("rv3_reference_lender_titles", "borrow.end", 17, (LENDER, 0, &[74])),
    ("rv3_reference_lender_titles", "borrow.end", 20, (LENDER, 0, &[71])),
    ("rv3_temporary_places", "borrow.end", 10, (BYPASS, 0, &[150, 151])),
    ("rv3_temporary_review", "borrow.end", 41, (BYPASS, 0, &[162])),
    ("rv3_write_targets", "borrow.stops", 37, (LATER, 4, &[100])),
    ("self_assign_mut_ref_1556", "borrow.end", 13, (REBORROW, 8, &[27])),
    ("self_assign_mut_ref_1556", "borrow.end", 24, (REBORROW, 6, &[54])),
    ("shapes/cr_o18_loop_later", "borrow.end", 9, (LENDER, 0, &[24])),
    ("shapes/cr_o18_loop_later", "borrow.end", 9, (LENDER, 2, &[36])),
    ("shapes/str8_loop_repoint_bottom_read_top", "borrow.end", 13, (LENDER, 2, &[259])),
    ("shapes/str8_loop_repoint_bottom_read_top", "borrow.end", 14, (LENDER, 0, &[226])),
    ("shapes/str8_loop_repoint_bottom_read_top", "borrow.end", 26, (BYPASS, 4, &[295])),
    ("shapes/str8_loop_repoint_bottom_read_top", "borrow.end", 30, (BYPASS, 4, &[293])),
    ("shapes/str8_loop_repoint_bottom_read_top", "borrow.end", 38, (LENDER, 1, &[315])),
    ("shapes/str8_loop_repoint_bottom_read_top", "borrow.end", 39, (LENDER, 0, &[239])),
    ("shapes/str8_match_arm_after_continuation", "borrow.end", 13, (LENDER, 0, &[155])),
    ("shared_reborrow_cell_1655", "last_use.path", 5, (ALIAS, 0, &[13])),
    ("skip_field_move_guards_1869", "borrow.continues", 23, (OTHER, 0, &[313])),
    ("store_through_mut_ref_1124", "borrow.end", 35, (LENDER, 0, &[190])),
    ("tuple_elem_holder_1454", "borrow.end", 16, (LENDER, 0, &[177])),
    ("two_field_borrow_through_ref_1080", "last_use.path", 28, (ALIAS, 0, &[140])),
    ("two_field_borrow_through_ref_1080", "last_use.path", 34, (ALIAS, 0, &[148])),
    ("two_field_borrow_through_ref_1080", "last_use.path", 40, (ALIAS, 0, &[156])),
    ("two_field_borrow_through_ref_1080", "last_use.path", 46, (ALIAS, 0, &[164])),
    ("two_field_borrow_through_ref_1080", "last_use.path", 58, (ALIAS, 1, &[183])),
    ("two_field_borrow_through_ref_1080", "last_use.path", 59, (ALIAS, 0, &[186])),
    ("two_field_borrow_through_ref_1080", "last_use.path", 67, (ALIAS, 0, &[194])),
    ("vfix14a2_nc7_else_branch_lenders", "borrow.end", 10, (LENDER, 0, &[405])),
    ("vfix14a2_nc7_else_branch_lenders", "borrow.end", 10, (LENDER, 1, &[405])),
    ("vfix14a2_nc7_else_branch_lenders", "borrow.end", 10, (LENDER, 2, &[405])),
    ("y2_owner_value", "borrow.end", 7, (LENDER, 0, &[94, 95])),
    // fam-1 round 2. Pin displayed occurrences, including infeasible MIR alternatives.
    ("assign_branch_keeps_ref_1430", "borrow.end", 18, (LENDER, 0, &[59])),
    ("assign_branch_keeps_ref_1430", "borrow.end", 18, (REACHED_LITERAL, 0, &[60])),
    ("assign_branch_keeps_ref_1430", "borrow.end", 24, (REACHED_LITERAL, 0, &[62])),
    ("assign_branch_reborrow_holder_1482", "borrow.end", 130, (ALWAYS_SOME, 0, &[1322])),
    ("assign_branch_reborrow_holder_1482", "borrow.end", 130, (ALWAYS_SOME, 2, &[1322])),
    ("boxed_closure_drop_1107", "borrow.already_over", 32, ("fam-1: no other normal branch keeps the loan alive", 4, &[105])),
    ("branch_extended_temp_1397", "borrow.end", 143, (BYPASS, 0, &[2235])),
    ("branch_local_ref_value_1453", "borrow.end", 30, (LENDER, 0, &[641])),
    ("branch_local_ref_value_1453", "borrow.end", 64, (LENDER, 0, &[643])),
    ("branch_local_ref_value_1453", "borrow.end", 20, (LENDER, 0, &[645])),
    ("branch_ref_if_addr", "borrow.end", 5, (REACHED_LITERAL, 0, &[15])),
    ("closure_capture_through_ref", "borrow.in_use", 13, (CAPTURE_SHARED, 0, &[15])),
    ("closure_in_one_line_arm_1420", "borrow.origin", 19, (ALWAYS_SOME, 0, &[70])),
    ("closure_in_one_line_arm_1420", "borrow.origin", 25, (ALWAYS_SOME, 0, &[81])),
    ("coerced_reborrow_end_1369", "borrow.end", 20, (CALL_PENDING, 6, &[155])),
    ("coerced_reborrow_end_1369", "borrow.end", 59, (CALL_PENDING, 4, &[214])),
    ("dead_loan_write_796", "borrow.end", 62, ("model limit: k is 9 so the arm keeping m cannot run", 0, &[448])),
    ("fubatch4_cond_assign_ref_loop_slant", "borrow.end", 10, (LENDER, 0, &[82])),
    ("fubatch4_cond_assign_ref_loop_slant", "borrow.end", 10, (EARLY_ISSUE, 0, &[84])),
    ("iter_mut_holder_1399", "borrow.end", 52, ("model limit: iter_mut of a single element always has a first item", 1, &[557])),
    ("known_bugs/1621_two_phase_reborrow", "borrow.end", 22, (OVERWRITE, 13, &[61])),
    ("known_bugs/1626_repoint_return_let_else", "borrow.end", 28, (LENDER, 0, &[239])),
    ("let_ref_arms_1069", "borrow.end", 11, (LENDER, 0, &[501])),
    ("mut_ref_to_ref_write_end_904", "borrow.end", 59, (REACHED_LITERAL, 0, &[204])),
    ("nrfix2_twophase_repoint", "borrow.end", 19, (OVERWRITE, 13, &[95])),
    ("nrfix2_twophase_repoint", "borrow.end", 24, (OVERWRITE, 12, &[107])),
    ("or_pattern_let_else_ref_different_places", "borrow.origin", 3, ("model limit: first tuple element is Some and wins the or-pattern", 0, &[32])),
    ("or_pattern_let_else_ref_different_places", "borrow.origin", 3, (PROJECTION, 0, &[38])),
    ("or_pattern_ref_tuple_scrutinee", "borrow.received", 5, (PROJECTION, 0, &[12])),
    ("or_pattern_ref_tuple_scrutinee", "borrow.received", 5, ("model limit: first element is None so only field 1 matches", 2, &[12])),
    ("ref_reassigned_other_ref_dead_1439", "borrow.end", 109, (EARLY_ISSUE, 0, &[900])),
    ("repoint_ref_cond_call_loan_1557", "borrow.end", 47, (REACHED_LITERAL, 0, &[375])),
    ("repoint_ref_cond_call_loan_1557", "borrow.end", 45, (REACHED_LITERAL, 0, &[376])),
    ("repoint_ref_cond_call_loan_1557", "borrow.end", 47, (LENDER, 0, &[377])),
    ("repoint_review", "borrow.last_holder", 74, ("fam-1: indirect assignment changed the referent before the read", 1, &[380])),
    ("repoint_review", "borrow.end", 74, (LENDER, 4, &[396])),
    ("rv3_1916_drop_holder_merge", "borrow.end", 12, (LENDER, 0, &[162])),
    ("rv3_1916_drop_holder_one_line", "borrow.end", 9, (LENDER, 0, &[54])),
    ("rv3_1916_drop_holder_short_circuit_release", "borrow.end", 12, (LENDER, 0, &[224])),
    ("rv3_facts_review_1833", "borrow.end", 209, (BYPASS, 0, &[363])),
    ("rv3_issues/1695_mut_read_then_oneline_if", "borrow.already_over", 4, ("fam-1: the other asserted arm reads the holder again", 3, &[20])),
    ("rv3_issues/1803_letchain_bool_between_refs", "borrow.chain_origin", 3, (CHAIN, 1, &[73, 76])),
    ("rv3_issues/1803_letchain_bool_between_refs", "borrow.chain_origin", 5, (CHAIN, 2, &[78])),
    ("rv3_issues/1803_letchain_bool_between_refs", "borrow.chain_origin", 6, (CHAIN, 4, &[79])),
    ("rv3_reference_lender_titles", "borrow.end", 20, ("model limit: black_box(true) returns true", 0, &[70])),
    ("rv3_v2_reference_contents", "borrow.end", 25, (LENDER, 0, &[215])),
    ("shapes/cr_o18_loop_later", "borrow.end", 9, (EARLY_ISSUE, 0, &[31])),
    ("shapes/str8_loop_repoint_bottom_read_top", "borrow.end", 13, (EARLY_ISSUE, 0, &[255])),
    ("shapes/str8_loop_repoint_bottom_read_top", "borrow.end", 26, (EARLY_ISSUE, 0, &[278])),
    ("shapes/str8_loop_repoint_bottom_read_top", "borrow.end", 38, (EARLY_ISSUE, 0, &[312])),
    ("shared_coerced_reborrow_939", "borrow.end", 45, (CALL_PENDING, 3, &[155])),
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
