//! Independent source experiments for visible Access claims. One edit in
//! each compilation so an inserted use cannot mask a second violation.
use super::*;
use serde_json::{json, Value};

pub fn check_permissions(
    src: &str,
    svg: &str,
    code: &str,
    records: &[Value],
    mut report: impl FnMut(Value),
) -> Result<(), String> {
    if has_marker(src) {
        return Err("hidden source lines".into());
    }
    let mut pts = Points {
        src: src.lines().map(str::to_owned).collect(),
        ..Default::default()
    };
    pts.visit_file(&syn::parse_file(src).map_err(|e| e.to_string())?);
    let mut d = drawing(svg, code)?;
    let tips: Vec<_> = d.segs.iter().map(|s| s.tip.clone()).collect();
    // Geometry alone selects probes. In particular the ordinary oracle
    // deliberately skips references, whose brackets describe their type.
    d.refs.clear();
    for (i, s) in d.segs.iter_mut().enumerate() {
        s.tip = format!("segment {i}");
    }
    let mut skips = Skips::new();
    let cases = claims(&pts, &d, &mut skips);
    let live = reachable(
        src,
        &pts,
        &cases.iter().map(|c| (c.func, c.line, c.entry)).collect(),
    )?;
    let mut tested = 0;
    for c in &cases {
        if !live.contains(&(c.func, c.line, c.entry)) {
            continue;
        }
        let Some(i) = c
            .tip
            .strip_prefix("segment ")
            .and_then(|s| s.parse::<usize>().ok())
        else {
            continue;
        };
        let segment = &d.segs[i];
        let mark = segment
            .id
            .rsplit_once('/')
            .filter(|(_, part)| matches!(*part, "line" | "side1" | "side2"))
            .map_or(segment.id.as_str(), |x| x.0);
        for r in records
            .iter()
            .filter(|r| r["mark"] == mark && r["fact"]["kind"] == "Access")
        {
            let f = &r["fact"];
            let state = &f["access"];
            let Some(k) = state
                .as_str()
                .or_else(|| state.as_object()?.keys().next().map(String::as_str))
            else {
                continue;
            };
            if !r["explain"]
                .as_str()
                .is_some_and(|text| tips[i].contains(text))
            {
                return Err(format!("detached record on {mark}"));
            }
            let read = match k {
                "SharedLoan" | "SharedDuring" | "Read" => true,
                "Reborrowed" | "Moved" | "Unavailable" | "Partial" | "PartMoved"
                | "BoxContents" | "UntilDead" | "ExclusiveLoan" => false,
                _ => continue,
            };
            let v = &c.var;
            let restricted = matches!(k, "SharedLoan" | "ExclusiveLoan");
            // A by-value operand of a Copy type is a copy. Establish
            // that independently with a trait obligation in the source.
            let free=&f["gap"];
            let writable=free["writable"].as_bool().unwrap_or(false);
            let moves = if restricted {
                let mut ins = entry_wrappers(c.entry.into_iter());
                let (line, col) = c.entry.map_or((c.line, None), |e| (e.at.0, Some(e.at.1)));
                ins.push((
                    line,
                    col,
                    format!("{{ fn check<T: Copy>(_: &T) {{}} check(&{v}); }}"),
                ));
                let (probe, _) = insert_lines(src, &ins);
                let copy = rustc_errors(&probe)?.is_empty();
                if k == "SharedLoan" && f["copy"].as_bool() != Some(copy) {
                    report(
                        json!({"mark":mark,"after":c.line,"kind":"copy type","expected":copy,"verdict":"challenge"}),
                    )
                }
                Some(copy && read)
            } else if free["movable"].as_bool()==Some(true) {
                Some(true)
            } else {
                None
            };
            for (kind, edit, expect) in [
                ("read", format!("let _ = &{v};"), Some(read)),
                ("move", format!("let _rv_consumed = {v};"), moves),
                (
                    "assign",
                    format!("{v} = {{ fn fresh<T>() -> T {{ loop {{}} }} fresh() }};"),
                    restricted.then_some(false).or(writable.then_some(true)),
                ),
                (
                    "mut",
                    format!("let _ = &mut {v};"),
                    restricted.then_some(false).or(writable.then_some(true)),
                ),
            ] {
                if expect.is_none() && std::env::var_os("RV3_ALL_EDITS").is_none() {
                    continue;
                }
                let mut ins = entry_wrappers(c.entry.into_iter());
                let (line, col) = c.entry.map_or((c.line, None), |e| (e.at.0, Some(e.at.1)));
                let id = ins.len();
                ins.push((line, col, edit.clone()));
                let (text, lines) = insert_lines(src, &ins);
                let errors = rustc_errors(&text)?;
                let direct = errors.iter().any(|(code, l, ..)| {
                    l.and_then(|n| lines.get(&n)) == Some(&id)
                        && code.as_deref().is_some_and(|x| {
                            CONFLICT.contains(&x)
                                || NO_VALUE.contains(&x)
                                || matches!(x, "E0506" | "E0507" | "E0499")
                        })
                });
                let verdict = match (expect, errors.is_empty(), direct) {
                    (None, ..) => "observation",
                    (Some(true), true, _) | (Some(false), false, true) => "agrees",
                    (Some(false), true, _) | (Some(true), false, true) => "challenge",
                    (Some(true), false, false)
                        if errors.iter().any(|(code, ..)| {
                            code.as_deref()
                                .is_some_and(|x| CONFLICT.contains(&x) || NO_VALUE.contains(&x))
                        }) =>
                    {
                        "challenge"
                    }
                    _ => "undecided",
                };
                tested += 1;
                report(
                    json!({"mark":mark,"after":c.line,"state":k,"kind":kind,"edit":edit,"expected":expect,"errors":errors,"verdict":verdict}),
                );
            }
        }
    }
    report(json!({"tested":tested,"skips":skips}));
    Ok(())
}

// The drawing convention permits a solid line after a partial move
// only when its tooltip explains that the whole is unusable. Derive
// both the type and the partial-move classification independently.
// No tooltip can remove a claim or change which probes get compiled.
pub(super) fn classified(
    src: &str,
    pts: &Points,
    mut d: Drawing,
    skips: &mut Skips,
    failures: &mut Vec<Violation>,
) -> Result<Vec<Claim>, String> {
    let tips: Vec<_> = d.segs.iter().map(|s| s.tip.clone()).collect();
    d.refs.clear();
    for (i, s) in d.segs.iter_mut().enumerate() {
        s.tip = format!("segment {i}");
    }
    let mut cases = claims(pts, &d, skips);
    let mut refs = HashMap::new();
    let mut selected = vec![];
    for mut c in cases.drain(..) {
        let Some(i) = c
            .tip
            .strip_prefix("segment ")
            .and_then(|s| s.parse::<usize>().ok())
        else {
            selected.push(c);
            continue;
        };
        let insert = |edit: String| {
            let mut ins = entry_wrappers(c.entry.into_iter());
            let (line, col) = c.entry.map_or((c.line, None), |e| (e.at.0, Some(e.at.1)));
            let id = ins.len();
            ins.push((line, col, edit));
            let (text, lines) = insert_lines(src, &ins);
            let site = lines.into_iter().find_map(|(n, j)| (j == id).then_some(n));
            (text, site)
        };
        let v = &c.var;
        let (program, site) = insert(format!("let _ = &{v}; // rv-oracle"));
        let errors = rustc_errors(&program)?;
        let direct = |code: &str| {
            errors
                .iter()
                .find(|(k, l, ..)| k.as_deref() == Some(code) && *l == site)
        };
        // There is a unique binding per function here (checked by
        // claims). A blanket impl on T would confuse Deref with &T.
        let k = (c.func, v.clone());
        if !refs.contains_key(&k) {
            let (typed,loc)=insert(format!("{{ trait RefSlot {{}} impl<T:?Sized> RefSlot for &T {{}} impl<T:?Sized> RefSlot for &mut T {{}} fn kind<T: ?Sized + RefSlot>(_: &T) {{}} kind(&{v}); }}"));
            let ds = rustc_errors(&typed)?;
            if ds
                .iter()
                .any(|(code, l, ..)| *l == loc && code.as_deref() == Some("E0277"))
            {
                refs.insert(k.clone(), false);
            } else if ds.is_empty()
                || ds.iter().all(|(code, ..)| {
                    code.as_deref()
                        .is_some_and(|x| NO_VALUE.contains(&x) || CONFLICT.contains(&x))
                })
            {
                refs.insert(k.clone(), true);
            }
        }
        if let Some((_, _, msg, _)) = direct("E0382") {
            if partly_msg(msg, v) {
                c.drawn = Drawn::PartlyMoved;
                // Mandatory explanation. A wrong affirmative sentence
                // cannot be used as a reason to exclude this candidate.
                if ![
                    "can’t use ",
                    "can’t read ",
                    "cannot use ",
                    "no whole use",
                    "can't be used as a whole",
                    "has no value",
                ]
                .iter()
                .any(|s| tips[i].contains(s))
                {
                    failures.push(Violation {
                        check: "oracle-moved",
                        line: c.line,
                        var: v.clone(),
                        text: format!(
                            "{} is missing its whole-use restriction, rustc reports {msg}",
                            d.segs[i].id
                        ),
                    });
                }
            } else if matches!(c.drawn, Drawn::Unassigned) {
                c.drawn = Drawn::Moved;
            }
        } else if refs.get(&k) == Some(&true)
            && matches!(c.drawn, Drawn::Shared | Drawn::Usable | Drawn::Unassigned)
            && direct("E0381").is_none()
        {
            // Hollow/solid on a reference describes the type. Still
            // compile and challenge the read at this exact source gap.
            if errors.is_empty() {
                *skips
                    .entry("rustc confirms a reference slot, read accepted")
                    .or_default() += 1;
                continue;
            }
            if tips[i].contains("can read")
                && errors
                    .iter()
                    .any(|(k, ..)| k.as_deref().is_some_and(|k| CONFLICT.contains(&k)))
            {
                failures.push(Violation {
                    check: "oracle-readable",
                    line: c.line,
                    var: v.clone(),
                    text: format!("{}: inserted read rejected {errors:?}", d.segs[i].id),
                });
            }
            *skips
                .entry("rustc confirms a reference slot, read changes borrow checking")
                .or_default() += 1;
            continue;
        }
        c.tip = tips[i].clone();
        selected.push(c);
    }
    Ok(selected)
}
