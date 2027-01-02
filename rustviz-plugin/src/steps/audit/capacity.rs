//! Bound the work before drawing. On a bounded transport, measure the
//! serialized answer too. Neither limit authorizes cutting a panel.
use super::*;
use crate::steps::page;
use rustc_middle::ty::TyCtxt;

#[derive(Debug)]
pub(in crate::steps) struct DoesNotFit;

impl std::fmt::Display for DoesNotFit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RustViz can’t fit this example on one page. Please try a smaller file.")
    }
}
impl std::error::Error for DoesNotFit {}

type Limits = BTreeMap<u32, Decision>;

// Work units are occurrences, gap answers and the demands in them.
// A pointer can inherit a path of field names from earlier
// selections. Pay for each additional component at its receipt,
// each active root answer and each observation of the contents.
// This is a separate resource from both MIR size and wire length.
// Reserve the page for the lighter drawings first, independent of
// the order in which the functions were discovered.
fn reserve(file: &Listing, records: &[Record], limit: usize) -> Limits {
    let mut work = Vec::new();
    for r in records {
        if file.author.owners.contains_key(&r.owner) {
            continue;
        }
        if let (Decision::Inside, Some(Ok(proof))) = (r.decision, &r.proof) {
            // Charge every occurrence before the fold. Even a
            // constant test with no variables still owes two legs.
            let cost = proof.iter().fold(0usize, |spent, walk| {
                let h = &walk.value.observed;
                let extra = |p: &history::Object| p.path.len().saturating_sub(1);
                let address_work = h
                    .shared
                    .targets
                    .values()
                    .chain(h.shared.contents.values().map(|c| &c.object))
                    .map(extra)
                    .fold(
                        spent
                            .saturating_add(h.events.len())
                            .saturating_add(h.turns.len()),
                        usize::saturating_add,
                    );
                h.gaps
                    .iter()
                    .flat_map(|g| &g.slots)
                    .fold(address_work, |n, a| {
                        let route = match a.state {
                            history::State::Full(k) => h.shared.targets.get(&k).map_or(0, extra),
                            _ => 0,
                        };
                        std::iter::once(a)
                            .chain(&a.fields)
                            .fold(n.saturating_add(route), |m, answer| {
                                m.saturating_add(1).saturating_add(answer.demands.len())
                            })
                    })
            });
            work.push((cost, r.owner));
        }
    }
    work.sort_unstable();
    let mut measured = 0usize;
    let mut limits = Limits::new();
    for (cost, owner) in work {
        let next = measured.saturating_add(cost);
        if next > limit {
            limits.insert(
                owner,
                Decision::TooLarge {
                    dimension: "marks",
                    measured: next,
                    limit,
                },
            );
        } else {
            measured = next;
        }
    }
    limits
}

// A prefix certificate, independent of the greedy loop. Read prices
// from the proposed history. In particular count active slots before
// looking at the demands. All kept prices must precede all refused
// prices, the kept total must fit, and *each* refusal must exceed the
// budget when added to that total.
fn verify_work(file: &Listing, records: &[Record], limits: &Limits, budget: usize) -> Result<()> {
    let mut spent = 0usize;
    let mut last = None;
    let mut outside = Vec::new();
    for r in records {
        if r.decision != Decision::Inside
            || file.author.owners.contains_key(&r.owner)
            || !matches!(r.proof, Some(Ok(_)))
        {
            continue;
        }
        let Some(Ok(h)) = &r.values else {
            bail!("work without a history")
        };
        ensure!(
            r.written.as_ref().is_ok_and(|f| f.ways == h.len()),
            "missing page visits"
        );
        let mut price = 0usize;
        for visit in h.iter() {
            let path = &visit.value;
            ensure!(visit.via.len() == path.turns.len(), "missing turn");
            price = price
                .saturating_add(visit.via.len())
                .saturating_add(path.events.len());
            let h = path;
            for observed in h.shared.contents.values() {
                price = price.saturating_add(observed.object.path.iter().skip(1).count());
            }
            // Count the appearances of each pointer installation first.
            let mut appearances = BTreeMap::<Id, usize>::new();
            for g in &h.gaps {
                ensure!(g.active.len() == g.slots.len(), "missing gap answer");
                price = price.saturating_add(g.active.len());
                for a in &g.slots {
                    if let history::State::Full(receipt) = a.state {
                        let count = appearances.entry(receipt).or_default();
                        *count = count.saturating_add(1);
                    }
                    price = price
                        .saturating_add(a.demands.len())
                        .saturating_add(a.fields.len());
                    for member in &a.fields {
                        ensure!(member.fields.is_empty(), "nested answer");
                        price = price.saturating_add(member.demands.len());
                    }
                }
            }
            for (receipt, address) in &h.shared.targets {
                let count = appearances
                    .get(receipt)
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(1);
                price =
                    price.saturating_add(count.saturating_mul(address.path.iter().skip(1).count()));
            }
        }
        let rank = (price, r.owner);
        if let Some(&why) = limits.get(&r.owner) {
            outside.push((rank, why));
        } else {
            spent = spent.saturating_add(price);
            last = last.max(Some(rank));
        }
    }
    ensure!(
        spent <= budget && outside.len() == limits.len(),
        "wrong page workload"
    );
    for (rank, why) in outside {
        let attempted = spent.saturating_add(rank.0);
        ensure!(
            last < Some(rank)
                && attempted > budget
                && why
                    == Decision::TooLarge {
                        dimension: "marks",
                        measured: attempted,
                        limit: budget
                    },
            "wrong page charge"
        );
    }
    Ok(())
}

// A second kind of refusal requires a complete earlier reply. Its
// actual length without LF must already reach the bound. Check the
// partition of measured groups without using their proposed order.
fn verify_cut(
    original: &Limits,
    cut: &Limits,
    groups: &[(usize, u32)],
    count: usize,
    json: usize,
    bound: usize,
) -> Result<()> {
    ensure!(
        count > 0
            && json >= bound
            && cut.len() == original.len() + count
            && original.iter().all(|(k, v)| cut.get(k) == Some(v)),
        "unjustified wire limit"
    );
    let mut kept = None;
    let mut removed = Vec::new();
    for &rank in groups {
        if let Some(&why) = cut.get(&rank.1) {
            ensure!(
                why == Decision::TooLarge {
                    dimension: "page",
                    measured: json + 1,
                    limit: bound
                },
                "wrong byte count"
            );
            removed.push(rank);
        } else {
            kept = kept.max(Some(rank));
        }
    }
    ensure!(
        removed.len() == count && kept < removed.into_iter().min(),
        "wrong order of page omissions"
    );
    Ok(())
}

impl Checked {
    fn bytes(&self) -> usize {
        // selection::deliver terminates the JSON record with LF.
        self.text.len().saturating_add(1)
    }
}

pub(in crate::steps) fn deliver(
    tcx: TyCtxt<'_>,
    file: &File,
    records: &mut [Record],
    byte_limit: Option<usize>,
    diagnostics: &mut drawing::Diagnostics,
) -> Result<String> {
    listing::inspect(tcx, file, records)?;
    drawing::recover(file, records, diagnostics, |records| {
        fit(tcx, file, records, byte_limit)
    })
}

fn fit(
    tcx: TyCtxt<'_>,
    file: &File,
    records: &[Record],
    byte_limit: Option<usize>,
) -> Result<String> {
    let budget = if byte_limit.is_some() { 16_384 } else { 65_536 };
    let limits = reserve(file, records, budget);
    verify_work(file, records, &limits, budget)?;
    let attempt = |limits: &Limits| {
        let page = page::offer(file, records, limits)?;
        inspect(tcx, file, records, page, limits)
    };
    let full = attempt(&limits)?;
    let Some(limit) = byte_limit.filter(|&v| full.bytes() > v) else {
        return Ok(full.text);
    };

    // We have an actual checked reply that is too large. Rank by
    // measured SVG group size, breaking ties by definition index.
    // A group's length is only a priority. Layout, notices and the
    // JSON quoting can change. Recheck and remeasure each new page.
    let excess = Decision::TooLarge {
        dimension: "page",
        measured: full.bytes(),
        limit,
    };
    let json = full.text.len();
    // Order by the writer's byte counts. Check each proposed cut
    // against the XML node ranges, still in source order.
    let mut sizes = full.written;
    drop(full.text);
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    let retry = |n| -> Result<Option<String>> {
        let mut cut = limits.clone();
        cut.extend(sizes.iter().take(n).map(|&(_, owner)| (owner, excess)));
        verify_cut(&limits, &cut, &full.measured, n, json, limit)?;
        let next = attempt(&cut)?;
        Ok((next.bytes() <= limit).then_some(next.text))
    };

    // Try just one first. Then keep a failing and a fitting prefix
    // until they are adjacent. No assumption of monotone byte size
    // and no claim of optimal packing.
    let mut hi = sizes.len();
    if hi == 0 {
        return Err(DoesNotFit.into());
    }
    if let Some(page) = retry(1)? {
        return Ok(page);
    }
    if hi == 1 {
        return Err(DoesNotFit.into());
    }
    let mut answer = retry(hi)?.ok_or(DoesNotFit)?;
    let mut lo = 1;
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if let Some(page) = retry(mid)? {
            answer = page;
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Ok(answer)
}

#[test]
fn each_page_refusal_needs_its_count_and_its_priority() {
    use crate::steps::{compiler_test::with_compiler, evidence, read, Trace};
    with_compiler("15/field_words", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let budget = 20;
        let exact = reserve(&file, &records, budget);
        assert!(!exact.is_empty() && exact.len() < records.len());
        verify_work(&file, &records, &exact, budget).unwrap();
        let mut altered = exact.clone();
        let Decision::TooLarge { measured, .. } = altered.values_mut().next().unwrap() else {
            panic!()
        };
        // Still too expensive, but no longer the right measurement.
        *measured += 1;
        assert!(verify_work(&file, &records, &altered, budget).is_err());
        let mut altered = exact.clone();
        let dropped = altered.pop_first().unwrap().1;
        let active = records
            .iter()
            .map(|r| r.owner)
            .find(|id| !exact.contains_key(id))
            .unwrap();
        altered.insert(active, dropped);
        assert!(verify_work(&file, &records, &altered, budget).is_err());
        assert!(verify_work(&file, &records, &Limits::new(), budget).is_err());
    });
    let old = Limits::new();
    let groups = [(50, 3), (60, 2), (60, 5)];
    let why = Decision::TooLarge {
        dimension: "page",
        measured: 501,
        limit: 500,
    };
    let valid = Limits::from([(5, why)]);
    verify_cut(&old, &valid, &groups, 1, 500, 500).unwrap();
    assert!(verify_cut(&old, &valid, &groups, 1, 499, 500).is_err());
    assert!(verify_cut(&old, &valid, &groups, 1, 501, 500).is_err());
    assert!(verify_cut(&old, &Limits::from([(2, why)]), &groups, 1, 500, 500).is_err());
}

#[test]
fn one_byte_over_keeps_the_smaller_of_two_near_ties() {
    use crate::steps::{compiler_test::with_compiler, evidence, read, Trace};
    with_compiler("15/page_order", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let full = fit(tcx, &file, &records, None).unwrap();
        let reply: serde_json::Value = serde_json::from_str(&full).unwrap();
        let timeline = reply["timeline_panel"].as_str().unwrap();
        let doc = Document::parse(timeline).unwrap();
        let groups: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_attribute("data-rv-owner"))
            .map(|n| timeline[n.range()].len())
            .collect();
        let [title, page_size] = groups[..] else {
            panic!("expected two drawings")
        };
        // Rounding in KiB would reverse this choice. The larger
        // group comes first and has the smaller definition index.
        assert!(
            title > page_size && title / 1024 == page_size / 1024,
            "need a near tie, got {groups:?}"
        );
        assert!(records[0].owner < records[1].owner);
        let fits = full.len() + 1;
        assert_eq!(fit(tcx, &file, &records, Some(fits)).unwrap(), full);
        let reduced = fit(tcx, &file, &records, Some(fits - 1)).unwrap();
        assert!(reduced.len() + 1 < fits);
        let result: serde_json::Value = serde_json::from_str(&reduced).unwrap();
        let list = &result["inventory"];
        assert_eq!(list[0]["name"], "title");
        assert_eq!(list[0]["drawn"], false);
        assert_eq!(list[0]["measured"], fits);
        assert_eq!(list[1]["name"], "page");
        assert_eq!(list[1]["drawn"], true);

        // Even an inexact size that preserves the order must fail.
        let mut altered = page::render(&file, &records);
        altered.group_bytes[0].0 += 1;
        let err = publish(tcx, &file, &records, altered).unwrap_err();
        assert!(err.to_string().contains("group sizes"), "{err:#}");
    });
}

#[test]
fn a_failed_drawing_gives_back_its_tracks_columns_and_page_budget() {
    use crate::steps::{compiler_test::with_compiler, evidence, read, Trace};
    with_compiler("4/tracks", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let full = fit(tcx, &file, &records, None).unwrap();
        let limit = Some(full.len()); // one byte too small with the LF
        let mut expected = read(tcx, &mut file);
        evidence(tcx, &file, &mut expected, Trace::Page);
        for r in &mut expected {
            if matches!(r.name.as_str(), "loops" | "left") {
                r.decision = Decision::InternalError;
            }
        }
        let wanted = fit(tcx, &file, &expected, limit).unwrap();

        // 'left' shares its row with 'right'. The builder has already
        // changed the row table when it runs off the end of the file.
        let left = records.iter_mut().find(|r| r.name == "left").unwrap();
        let h = left.values.as_mut().unwrap().as_mut().unwrap().single_mut();
        h.events[0].row = file.lines.len() + 3;
        // A separate error in the reader of the first body, found
        // only after the second attempt has drawn both panels.
        let loops = records.iter_mut().find(|r| r.name == "loops").unwrap();
        let proof = loops.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
        proof.observed.exit.clear();
        let mut log = drawing::Diagnostics::default();
        let got = deliver(tcx, &file, &mut records, limit, &mut log).unwrap();
        assert!(
            got == wanted,
            "the failed attempts changed the delivered bytes"
        );
        assert!(
            log.text.contains("couldn't draw left") && log.text.contains("wrong exit state"),
            "{}",
            log.text
        );
        assert_eq!(log.text.lines().count(), 2, "{}", log.text);
        let page: serde_json::Value = serde_json::from_str(&got).unwrap();
        assert_eq!(
            page["notes"][0],
            "Not drawn because of an error in RustViz: `loops`, `left`."
        );
        assert_eq!(page["inventory"][3]["name"], "right");
        assert_eq!(page["inventory"][3]["drawn"], true);
        assert_eq!(page["inventory"][1]["drawn"], true);
        // The same disposition supplied as an input has no witness.
        assert!(deliver(tcx, &file, &mut expected, limit, &mut log).is_err());
    });
}

#[test]
fn strict_mode_stops_on_the_same_error_a_teacher_can_report() {
    use crate::steps::{compiler_test::with_compiler, evidence, read, Trace};
    // Change the environment in an isolated child, never in another
    // test's compiler. No fault-injection switch in the shipped plugin.
    if std::env::var_os("RUSTVIZ_STRICT").is_none_or(|v| v != "1") {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("strict_mode_stops_on_the_same_error_a_teacher_can_report")
            .env("RUSTVIZ_STRICT", "1")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
        return;
    }
    with_compiler("15/groups", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records
            .iter_mut()
            .find(|r| r.name == "independent")
            .unwrap();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
        proof.observed.exit.clear();
        let mut strict = drawing::Diagnostics::for_command(true);
        let error = deliver(tcx, &file, &mut records, None, &mut strict).unwrap_err();
        assert!(error.to_string().contains("internal error at"), "{error:#}");
        assert!(error.to_string().contains("RUSTVIZ_STRICT=1"), "{error:#}");

        let mut ordinary = drawing::Diagnostics::default();
        let text = deliver(tcx, &file, &mut records, None, &mut ordinary).unwrap();
        assert!(ordinary
            .text
            .contains("groups.rs:7: couldn't draw independent"));
        let page: serde_json::Value = serde_json::from_str(&text).unwrap();
        let warnings = page["author_warnings"].as_array().unwrap();
        assert!(!warnings.iter().any(|w| w[0] == 8 || w[0] == 9));
        assert!(warnings.iter().any(|w| w[0] == 14));
    });
}

#[test]
fn field_paths_are_charged_at_each_observation_and_break() {
    use crate::steps::{compiler_test::with_compiler, evidence, read, Trace};
    with_compiler("73/scores", |tcx, mut file| {
        let mut rows = read(tcx, &mut file);
        rows.retain(|r| r.name == "change");
        evidence(tcx, &file, &mut rows, Trace::Page);
        // 23 operations and 118 answers and demands, including
        // the answers for game.scores.left and .right. Two second
        // selectors, repeated on eleven lines and five accesses.
        let price = 23 + 118 + 2 + 11 + 5;
        let low = reserve(&file, &rows, price - 1);
        assert_eq!(low.len(), 1);
        verify_work(&file, &rows, &low, price - 1).unwrap();
        assert!(reserve(&file, &rows, price).is_empty());
        assert!(verify_work(&file, &rows, &low, price).is_err());
    });
}
