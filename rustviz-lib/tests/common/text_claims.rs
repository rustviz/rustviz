//! Test-only v1 text oracle. The producer supplies propositions, never
//! truth. All paths, operands, definitions and uses come from rustc.
//! TEXT_ORACLE_LEDGER=/path writes a physical claim ledger as JSON lines.

mod fam3;
mod fam4;
mod fam5;

#[path = "../../../rustviz-plugin/src/text_oracle/paths.rs"]
mod paths;
#[path = "../../../rustviz-plugin/src/text_oracle/surface.rs"]
mod surface;
#[path = "../../../rustviz-plugin/src/text_oracle/witness.rs"]
mod witness;
include!("../../../rustviz-plugin/src/text_oracle/claims.rs");

// This harness compiles the same path proof without rustc_private.
type VisitSet<T> = std::collections::HashSet<T>;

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
            let verdict = if let Some(b) = b {
                evaluate(
                    graphs.entry(c.body).or_insert_with(|| paths::Graph::new(b, bodies)),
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
                let target = if status=="pass" && r.destination.is_some() {
                    graphs.get(&c.body).and_then(|g|paths::movement_target(g,c,&obs,&slot.text,&r))
                } else {None};
                run.ledger.push(serde_json::json!({"name":name,"target":r.target,"bounded":r.complete,"complete":status=="pass" && coverage::complete(c,&r,&slot.text,target.as_deref()),"relation":target,"cache":cache,"compiler":b.map(|x|&x.mir.function),"ordinal":r.ordinal,"row":r.row,"clause":r.clause,"id":c.id,"template":c.template,"function":c.function,"subject":c.subject.binding,"flow":c.subject.flow,"loan":c.subject.loan,"issue":c.subject.issue,"origin":c.subject.origin,"range":r.range,"qualifier":r.qualifier,"text":r.text,"old":c.computed.as_ref().map(|v|&v.old),"status":status,"why":why,"witness":c.witness}));
            }
        }
        Ok(())
    })?;
    Ok(run)
}

// The row is a display key only. Pin the physical occurrences as
// well, so fixing one or adding a second failure on a row trips the gate.
type Cause = (&'static str, usize, &'static [usize]);
// A displayed contradiction is a regression, including on range loops.
const KNOWN_TEXT_FAILURES: &[(&str, &str, u32, Cause)] = &[];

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
