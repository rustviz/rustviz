//! Independent source experiments for visible Access claims. One edit in
//! each compilation so an inserted use cannot mask a second violation.
use super::*;
use serde_json::{json, Value};

// A local called check must still be tested for Copy, including when
// the probe reads one of its fields. Use the helper as a value outside
// its block so that a learner's binding is always in scope.
fn copy_probe(var: &str) -> String {
    format!("({{ fn check<T: Copy>(_: &T) {{}} check }})(&{var});")
}

#[test]
fn cp89_permission_copy_probe_uses_the_learner_binding() {
    if std::env::var("RV3_ORACLE").as_deref() != Ok("1") {
        return;
    }
    let errors = |v: &str| {
        let body = copy_probe(v);
        let src = format!("fn demo(check: (String, u8)) {{\n    {body}\n}}\n");
        rustc_errors(&src).unwrap()
    };
    for v in ["check", "check.0"] {
        let ds = errors(v);
        assert!(ds.iter().any(|(code, at, ..)| code.as_deref() == Some("E0277") && *at == Some(2)), "{v}: {ds:?}");
    }
    let ds = errors("check.1");
    assert!(ds.is_empty(), "{ds:?}");
}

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
            // A constraint can be conditional at joins. Challenge
            // even these at every editable gap: inspect successful
            // edits separately from unconditionally denied ones.
            let read = match k {
                "Pending"=>true,
                "CheckedLoan" | "Crossing" if state[k]["reserved"]==true => true,
                "CheckedLoan" | "Crossing" | "AtBranch" | "Constraint"=>!state[k]["mutable"].as_bool().ok_or("no loan kind")?,
                "SharedLoan" | "SharedDuring" | "Read" => true,
                "Reborrowed" | "Moved" | "Unavailable" | "Partial" | "PartMoved"
                | "BoxContents" | "UntilDead" | "ExclusiveLoan" => false,
                _ => continue,
            };
            // Reborrowing *m restricts access through m, while the
            // slot containing m may remain readable or assignable.
            let through=matches!(k,"Constraint"|"Crossing") && state[k]["through"]==true;
            let referent;
            let v=if through{referent=format!("*{}",c.var);&referent}else{&c.var};
            let restricted = matches!(k, "SharedLoan" | "ExclusiveLoan" | "Constraint" | "Pending" | "CheckedLoan" | "AtBranch" | "Crossing");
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
                    copy_probe(v),
                ));
                let (probe, _) = insert_lines(src, &ins);
                let copy = rustc_errors(&probe)?.is_empty();
                if k == "SharedLoan" && f["copy"].as_bool() != Some(copy) {
                    report(
                        json!({"mark":mark,"after":c.line,"kind":"copy type","expected":copy,"verdict":"challenge"}),
                    )
                }
                if matches!(k,"Constraint"|"Crossing"|"CheckedLoan"|"AtBranch") && read && f["copy"]==true {
                    // An immutable loan of one field alone makes no
                    // assertion about the ability to read all siblings.
                    None
                }else{Some(copy && read)}
            } else if free["movable"].as_bool()==Some(true) {
                Some(true)
            } else {
                None
            };
            for (kind, edit, expect) in [
                ("read", format!("let _ = &{v};"), (!matches!(k,"Constraint"|"Crossing"|"CheckedLoan"|"AtBranch") || !read).then_some(read)),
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
                let (text, mut lines) = insert_lines(src, &ins);
                let mut errors = rustc_errors(&text)?;
                let mut edit = edit;
                let mut unsized_probe = None;
                // An unsized slice cannot itself be the target of an
                // assignment or a by-value local. Keep that result, then
                // test the same operation on a sized element. If that
                // element cannot be moved out by index, replace it. E0507
                // alone is not evidence of a competing loan.
                if through && matches!(kind,"move"|"assign") && !errors.is_empty()
                    && errors.iter().all(|(code,_,msg,_)|code.as_deref()==Some("E0277") &&
                        msg.contains("the size for values of type `[")) {
                    let original=json!({"edit":edit,"errors":errors});
                    edit=edit.replace(v,&format!("({v})[0]"));
                    ins[id].2=edit.clone();
                    let (text,mapping)=insert_lines(src,&ins);
                    lines=mapping;
                    errors=rustc_errors(&text)?;
                    let mut indexed=None;
                    if kind=="move" && errors.iter().any(|(code,..)|code.as_deref()==Some("E0507")) {
                        indexed=Some(json!({"edit":edit,"errors":errors}));
                        edit=format!("let _rv_consumed = std::mem::replace(&mut ({v})[0], {{ fn fresh<T>() -> T {{ loop {{}} }} fresh() }});");
                        ins[id].2=edit.clone();
                        let (text,mapping)=insert_lines(src,&ins);
                        lines=mapping;
                        errors=rustc_errors(&text)?;
                    }
                    unsized_probe=Some(json!({"whole":original,"indexed":indexed}));
                }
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
                    json!({"mark":mark,"after":c.line,"state":k,"kind":kind,"edit":edit,"unsized_probe":unsized_probe,"expected":expect,"errors":errors,"verdict":verdict}),
                );
            }
        }
    }
    report(json!({"tested":tested,"skips":skips}));
    Ok(())
}

// Keep the operand outside the helper's scope. In a block containing
// fn kind, a use of an outer binding also named kind would instead
// resolve to the function. Returning the function item preserves the
// exact trait obligation on T, including for fields and unsized types.
fn slot_probe(var: &str, mutable: Option<bool>) -> String {
    let shared = "impl<T: ?Sized> RefSlot for &T {}";
    let unique = "impl<T: ?Sized> RefSlot for &mut T {}";
    let types = match mutable {
        Some(true) => unique.to_owned(),
        Some(false) => shared.to_owned(),
        None => format!("{shared} {unique}"),
    };
    format!("({{ trait RefSlot {{}} {types} fn kind<T: ?Sized + RefSlot>(_: &T) {{}} kind }})(&{var});")
}

// An exact claim about the slot's type can be challenged separately.
// This never decides whether to check an owner's read or exclusive loan.
fn slot_words(var: &str, text: &str) -> Option<bool> {
    match text.strip_prefix(var)? {
        " holds an immutable reference here." | " holds an immutable reference."
        | " is an immutable reference." => Some(false),
        " holds a mutable reference here." | " holds a mutable reference."
        | " is a mutable reference." => Some(true),
        _ => None,
    }
}

// Read the complete restriction. Require the queried whole and two
// different direct fields of it in both styles. The caller still
// checks the two field reads independently at the same source gap.
fn checked_fields<'a>(var: &str, tip: &'a str, brief: &str) -> Option<(&'a str, &'a str)> {
    let (line, action) = tip.strip_prefix("Rust counts L")?.split_once("’s move of ")?;
    let (moved, result) = action.split_once(
        " even though that line never runs. After the branches meet, you can read ",
    )?;
    let readable = result.strip_suffix(&format!(" but not all of {var}."))?;
    let field = |s: &str| s.strip_prefix(var).and_then(|t| t.strip_prefix('.'))
        .is_some_and(|t| !t.contains('.') && place_name(s).as_deref() == Some(s));
    if line.parse::<u32>().ok()? == 0 || moved == readable || !field(moved) || !field(readable)
        || brief != format!("The move of {moved} on L{line} never runs but counts. {readable} stays readable, not all of {var}.")
    {
        return None;
    }
    Some((moved, readable))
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
    let mut kind_errors = HashMap::new();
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
            let (typed, loc) = insert(slot_probe(v, None));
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
        // The reference convention is independent of text. If the
        // reader sees an explicit type, test that claim as well. A
        // Deref impl on an owner must never suffice for this check.
        for words in [&tips[i], &d.segs[i].brief] {
            let Some(mutable) = slot_words(v, words) else { continue };
            let id = (k.clone(), mutable);
            let rejected = if let Some(&no) = kind_errors.get(&id) {
                no
            } else {
                let (probe, loc) = insert(slot_probe(v, Some(mutable)));
                let ds = rustc_errors(&probe)?;
                let no = ds.iter().any(|(code, l, ..)| loc.is_some() && *l == loc && code.as_deref() == Some("E0277"));
                if no || ds.is_empty() {
                    kind_errors.insert(id, no);
                }
                no
            };
            if rejected {
                failures.push(Violation {
                    check: "oracle-reference",
                    line: c.line,
                    var: v.clone(),
                    text: format!("{}: rustc rejects the stated reference type in {words:?}", d.segs[i].id),
                });
                break;
            }
        }
        if let Some((_, _, msg, _)) = direct("E0382") {
            if partly_msg(msg, v) {
                c.drawn = Drawn::PartlyMoved;
                // Mandatory explanation. A wrong affirmative sentence
                // cannot be used as a reason to exclude this candidate.
                let checked = if let Some((gone, kept)) = checked_fields(v, &tips[i], &d.segs[i].brief) {
                    let (first, at) = insert(format!("let _ = &{gone};"));
                    let (second, _) = insert(format!("let _ = &{kept};"));
                    at.is_some() && rustc_errors(&first)?.iter().any(|(code, l, ..)| {
                        *l == at && code.as_deref() == Some("E0382")
                    }) && rustc_errors(&second)?.is_empty()
                } else {
                    false
                };
                if !checked && ![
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
