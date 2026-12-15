// The same six programs also run as executables. Pair each positive
// claim with a wrong field, path, origin, mode or appended relation.
// Use the driver's MIR, without the producer's account of it.
use super::*;

#[test]
fn cov3b_independent_controls() {
    let mut errors = Vec::new();
    for (case, src) in [
        (
            "arm",
            include_str!("../../fixtures/text_claims/cov3b/arm.rs"),
        ),
        (
            "alias",
            include_str!("../../fixtures/text_claims/cov3b/alias.rs"),
        ),
        (
            "call",
            include_str!("../../fixtures/text_claims/cov3b/call.rs"),
        ),
        (
            "capture",
            include_str!("../../fixtures/text_claims/cov3b/capture.rs"),
        ),
        (
            "iteration",
            include_str!("../../fixtures/text_claims/cov3b/iteration.rs"),
        ),
        (
            "swap",
            include_str!("../../fixtures/text_claims/cov3b/swap.rs"),
        ),
    ] {
        let src = src.replace(
            "include!(\"checks.inc\");",
            include_str!("../../fixtures/text_claims/cov3b/checks.inc"),
        );
        let bodies = holders::nll_bodies(&src).unwrap();
        for f in [
            "staged",
            "transfer",
            "adjusted",
            "results",
            "release",
            "partial",
            "conditional",
            "unconditional",
            "references",
            "relation",
            "loan",
            "format_pair",
        ] {
            let b = bodies.iter().find(|b| b.mir.function == f).unwrap();
            let m = &b.mir;
            let g = paths::Graph::new(b, &bodies);
            let name = |n: &str| *m.names.iter().find(|(_, s)| s.as_str() == n).unwrap().0;
            let call = |n: &str| {
                *m.steps
                    .iter()
                    .find(|(_, s)| s.operation == format!("call:{n}"))
                    .unwrap()
                    .0
            };
            let loc = |(bb, i): Loc| format!("bb{bb}[{i}]");
            let mut probe = |tag: &str,
                             l: u32,
                             fields: &[usize],
                             at: Loc,
                             stop: Option<Loc>,
                             words: &str,
                             want: bool| {
                let slot = fields
                    .iter()
                    .fold(m.names[&l].clone(), |s, i| format!("{s}.{i}"));
                let p = loc(at);
                let mut v = record(m.id.unwrap(), f, l, &slot, &p, "yes");
                let r = &mut v["records"][0];
                r["text"] = json!(words);
                r["range"] = json!([0, words.len()]);
                let c = &mut r["claims"][0];
                c["subject"]["fields"] = json!(fields);
                c["marks"] = json!([format!("Operand({p})")]);
                c["template"] = json!(tag);
                let phase = if tag == "binding.install" {
                    "AfterNormal"
                } else {
                    "Before"
                };
                c["witness"] = json!(format!("Point({phase}({p}))"));
                if let Some(q) = stop {
                    c["window"] = json!("Throughout");
                    c["witness"] = json!(format!(
                        "DrawnSpan {{ from: Before({p}), to: [Before({})], avoid: [], arms: [] }}",
                        loc(q)
                    ));
                }
                if tag == "init.staged" {
                    let end = m
                        .steps
                        .iter()
                        .find(|(_, s)| {
                            s.stmt.starts_with("FakeRead(ForLet(")
                                && s.stmt.contains(&format!("_{l})"))
                        })
                        .unwrap()
                        .0;
                    c["completion"] = json!(loc(*end));
                }
                if matches!(tag, "scope_end" | "moved") {
                    c["witness"] = json!(format!("Point(At({p}))"));
                }
                if tag == "flow.passed" {
                    c["witness"] = json!(format!("Point(At({p}))"));
                    c["subject"]["flow"] =
                        json!({"PassedByRef":{"mutable":false,"callee":at,"arg":0}});
                } else if tag == "borrow.issue" {
                    c["subject"]["issue"] = json!(p);
                    c["subject"]["loan"] =
                        json!(b.issued.iter().find(|(_, p)| *p == at).unwrap().0);
                    c["witness"] = json!(format!("Point(At({p}))"));
                    r["kind"] = json!("dot");
                } else if tag.starts_with("borrow.") {
                    let base = if f == "relation" { name("owner") } else { l };
                    let &(k, i) = b
                        .issued
                        .iter()
                        .find(|(_, i)| {
                            if tag == "borrow.origin" {
                                *i == at
                            } else {
                                b.mir.steps[i].inputs.iter().any(|a| a.local == base)
                            }
                        })
                        .unwrap();
                    let end = tag == "borrow.end";
                    let next = loc(b.succ[&at][0]);
                    v = loan_record(
                        m.id.unwrap(),
                        f,
                        l,
                        &slot,
                        k,
                        base,
                        &loc(i),
                        end.then_some((p.as_str(), next.as_str())),
                        tag,
                        if end { "End" } else { "Origin" },
                        words,
                    );
                }
                let r = surface::Record::deserialize(&v["records"][0]).unwrap();
                let c = &r.claims[0];
                let obs = witness::parse(&c.witness).unwrap();
                let result = evaluate(&g, c, &obs, &r, &slot);
                let yes = matches!(result, Verdict::Pass(_));
                // A real endpoint cannot license an adjoining clause,
                // even with an otherwise valid first sentence.
                if yes {
                    let stem = words.trim_end_matches('.');
                    let bounds = [0, stem.len()];
                    assert!(surface::complete(stem, &[], bounds, None));
                    assert!(surface::complete(
                        &format!("{stem}. Next."),
                        &[],
                        bounds,
                        None
                    ));
                    assert!(!surface::complete(
                        &format!("{stem}; it moves owner."),
                        &[],
                        bounds,
                        None
                    ));
                    assert!(!surface::complete(
                        &format!("{stem} through wrong."),
                        &[],
                        bounds,
                        None
                    ));
                }
                let row = format!(
                    "{case}\t{f}\t{tag}\t{slot}\t{p}\t{}\t{words}\t{want}\t{result:?}",
                    m.steps[&at].stmt
                );
                eprintln!("CHECK\t{row}");
                if yes != want {
                    errors.push(row)
                }
            };
            match f {
                "transfer" => {
                    let local = name("value");
                    let at = *m
                        .steps
                        .iter()
                        .find(|(_, s)| s.operation.ends_with("::drop"))
                        .unwrap()
                        .0;
                    let moved = *m
                        .steps
                        .iter()
                        .find(|(_, s)| {
                            s.inputs
                                .iter()
                                .any(|a| a.local == local && a.mode == "move")
                        })
                        .unwrap()
                        .0;
                    let from = loc(moved);
                    let to = loc(at);
                    let mut v = record(m.id.unwrap(), f, local, "value", &from, "yes");
                    let raw = &mut v["records"][0];
                    raw["kind"] = json!("arrow");
                    raw["text"] = json!("Move from value");
                    raw["range"] = json!([0, 15]);
                    raw["claims"][0]["template"] = json!("moved");
                    raw["claims"][0]["witness"] = json!(if at == moved {
                        format!("Point(At({to}))")
                    } else {
                        format!("Union([Point(At({from})), Point(At({to}))])")
                    });
                    if at != moved {
                        raw["claims"][0]["support"]["atoms"] =
                            json!([{"obs":0,"guards":[]},{"obs":1,"guards":[]}]);
                        raw["claims"][0]["support"]["yes"] = json!([0, 1]);
                        raw["claims"][0]["selected"] = json!([0, 1]);
                    }
                    let mut r = surface::Record::deserialize(&*raw).unwrap();
                    let c = &r.claims[0];
                    let obs = witness::parse(&c.witness).unwrap();
                    let verdict = evaluate(&g, c, &obs, &r, "value");
                    assert!(matches!(verdict, Verdict::Pass(_)), "{verdict:?}");
                    for (n, expected) in [
                        ("drop", true),
                        ("consume", false),
                        ("drop because x was moved", false),
                    ] {
                        let full = format!("Move from value to {n}");
                        assert!(!surface::complete(&full, &[], [0, 15], None));
                        r.destination = Some(n.into());
                        let target = paths::movement_target(&g, c, &obs, "value", &r);
                        eprintln!("CHECK\t{case}\t{f}\tmoved.target\tvalue\t{to}\t{}\t{full}\t{expected}\t{target:?}",m.steps[&at].stmt);
                        assert_eq!(target.is_some(), expected);
                    }
                }
                "results" => {
                    let n = name("size");
                    let at = *m
                        .steps
                        .iter()
                        .find(|(_, s)| s.dest.as_ref().is_some_and(|d| d.0 == n))
                        .unwrap()
                        .0;
                    for (call, expected) in [
                        ("len", true),
                        ("data.len", true),
                        ("other.len", false),
                        ("data.capacity", false),
                    ] {
                        probe(
                            "binding.install",
                            n,
                            &[],
                            at,
                            None,
                            &format!("size receives the value returned by {call}."),
                            expected,
                        )
                    }
                }
                "adjusted" => {
                    let l = name("list");
                    for (mode, kind, method, adv, end) in [
                        ("shared", "shared", "first", "immutably", "is read-only"),
                        ("mut", "mutable", "first_mut", "mutably", "can't be used"),
                    ] {
                        let at=b.issued.iter().map(|&(_,p)|p).filter(|p|matches!(m.steps[p].inputs.as_slice(),[a] if a.local==l && a.path=="_" && a.mode==mode)).min().unwrap();
                        for (callee, expected) in [(method, true), ("last", false)] {
                            probe("borrow.issue",l,&[],at,None,&format!("list is prepared for {callee} by {kind} reference (as self, implicitly borrowed)."),expected);
                            probe("borrow.issue",l,&[],at,None,&format!("list is passed to {callee} by {kind} reference (as self, implicitly borrowed)."),expected);
                            probe("borrow.origin",l,&[],at,None,&format!("list's resource is {adv} borrowed by {callee}; list {end} while the borrow is live."),expected);
                        }
                    }
                }
                "staged" => {
                    let a = name("a");
                    let saved = name("saved");
                    let input = name("input");
                    let at = |l| {
                        *m.steps
                            .iter()
                            .find(|(_, s)| s.dest.as_ref().is_some_and(|d| d.0 == l))
                            .unwrap()
                            .0
                    };
                    let v = at(a);
                    let w = at(saved);
                    let after = |(bb, i): Loc| (bb, i + 1);
                    let end = *m
                        .steps
                        .iter()
                        .find(|(_, s)| s.stmt == format!("StorageDead(_{a});"))
                        .unwrap()
                        .0;
                    probe("scope_end", a, &[], end, None, "a goes out of scope", true);
                    probe(
                        "scope_end",
                        a,
                        &[],
                        end,
                        None,
                        "a goes out of scope at the end of each pass; nothing is dropped",
                        false,
                    );
                    probe(
                        "init.staged",
                        a,
                        &[],
                        v,
                        Some(after(v)),
                        "After the branches join, a holds this value",
                        true,
                    );
                    probe(
                        "init.staged",
                        a,
                        &[],
                        v,
                        Some(after(v)),
                        "It is stored in a after the branches join",
                        false,
                    );
                    probe(
                        "init.staged",
                        a,
                        &[],
                        v,
                        Some(after(v)),
                        "a is initialized with it when the loop ends",
                        false,
                    );
                    probe(
                        "owns",
                        a,
                        &[],
                        after(v),
                        Some(after(after(v))),
                        "a is the owner of the resource",
                        false,
                    );
                    probe(
                        "owns",
                        saved,
                        &[],
                        after(w),
                        Some(after(after(w))),
                        "saved is the owner of the resource",
                        true,
                    );
                    probe(
                        "moved",
                        saved,
                        &[],
                        at(name("get")),
                        None,
                        "Closure capture (move) from saved",
                        true,
                    );
                    probe(
                        "moved",
                        input,
                        &[],
                        w,
                        None,
                        "Closure capture (move) from input",
                        false,
                    );
                    probe(
                        "moved",
                        input,
                        &[],
                        w,
                        None,
                        "input is moved into the call",
                        false,
                    );
                }
                "partial" => {
                    let pair = name("pair");
                    for (label, full) in [("missing", false), ("restored", true)] {
                        for (field, slot, live) in [
                            (&[][..], "pair", full),
                            (&[0][..], "pair.0", full),
                            (&[0, 0][..], "pair.0.0", full),
                            (&[0, 1][..], "pair.0.1", true),
                            (&[1][..], "pair.1", true),
                        ] {
                            probe(
                                "binding.join",
                                pair,
                                field,
                                call(label),
                                None,
                                &format!(
                                    "On every path that reaches this point, {slot} holds a value"
                                ),
                                live,
                            );
                        }
                    }
                    let at = *m
                        .steps
                        .iter()
                        .find(|(_, s)| {
                            s.dest
                                .as_ref()
                                .is_some_and(|(l, path, _)| *l == pair && path == "_.0.0")
                        })
                        .unwrap()
                        .0;
                    for (i, live) in [(0, true), (1, false)] {
                        probe(
                            "binding.install",
                            pair,
                            &[0, i],
                            at,
                            None,
                            &format!("pair.0.{i} acquires ownership of a resource"),
                            live,
                        );
                    }
                }
                "conditional" | "unconditional" => {
                    let item = name("item");
                    let at = *m
                        .steps
                        .iter()
                        .find(|(_, s)| s.dest.as_ref().is_some_and(|d| d.0 == item && d.1 == "_"))
                        .unwrap()
                        .0;
                    for (flag,tail) in [(false,"; its previous resource is dropped"),(true,". Its previous resource is dropped here if it still holds it. Rust tracks this with a runtime drop flag")] {
                        probe("binding.install",item,&[],at,None,&format!("item acquires ownership of a new resource{tail}"),flag==(f=="conditional"));
                    }
                    probe("binding.install",item,&[],at,None,"item acquires ownership of a new resource; its previous resource is copied",false);
                }
                "references" => {
                    for (holder, owner, live) in [
                        ("r", "owner", true),
                        ("r", "other", false),
                        ("wrong", "owner", false),
                    ] {
                        probe("binding.holds",name(holder),&[],call("seen"),Some(call("consume")),&format!("{holder} holds an immutable reference; it can read the borrowed value. {holder} is a shared reference to {owner}"),live);
                    }
                }
                "format_pair" => {
                    let points: Vec<_> = m
                        .steps
                        .iter()
                        .filter(|(_, s)| s.operation.starts_with("call:core::fmt::rt::Argument::"))
                        .map(|(p, _)| *p)
                        .collect();
                    assert_eq!(points.len(), 2);
                    for (i, p) in points.into_iter().enumerate() {
                        for (j, n) in ["left", "right"].into_iter().enumerate() {
                            probe("flow.passed",name(n),&[],p,None,&format!("format! borrows {n} for formatting through an implicit shared reference"),i==j);
                            probe("flow.passed",name(n),&[],p,None,&format!("println! borrows {n} for formatting through an implicit shared reference"),false);
                        }
                    }
                }
                "loan" => {
                    let o = name("owner");
                    let mut points: Vec<_> = b
                        .issued
                        .iter()
                        .filter_map(|(_, i)| {
                            b.mir.steps[i]
                                .inputs
                                .iter()
                                .any(|a| a.local == o)
                                .then_some(*i)
                        })
                        .collect();
                    points.sort();
                    assert_eq!(points.len(), 2);
                    for (index, p) in points.into_iter().enumerate() {
                        for (field, target) in [(&[0, 0][..], "hold.0.0"), (&[0][..], "hold.0")] {
                            probe(
                                "borrow.issue",
                                name("hold"),
                                field,
                                p,
                                None,
                                &format!("{target} is a shared reference to owner."),
                                index == 0 && field.len() == 2,
                            );
                            probe(
                                "borrow.issue",
                                name("hold"),
                                field,
                                p,
                                None,
                                &format!("{target} is a mutable reference to owner."),
                                false,
                            );
                        }
                    }
                }
                "release" => {
                    for (target, ok) in [
                        ("pair.0's value", true),
                        ("pair.1's value", false),
                        ("pair.0's resource", false),
                    ] {
                        probe(
                            "borrow.end",
                            name("pair"),
                            &[],
                            call("consume"),
                            None,
                            &format!("{target} is no longer immutably borrowed."),
                            ok,
                        );
                    }
                }
                "relation" => {
                    for (who, target, ok) in [
                        ("r", "owner", true),
                        ("r", "r", false),
                        ("other", "owner", false),
                    ] {
                        probe("borrow.end",name("r"),&[],call("consume"),None,&format!("{who}'s immutable borrow ends; the borrow checker tracks a borrow of {target} here."),ok);
                    }
                    let o = name("owner");
                    for (tag,at,text) in [("borrow.origin",b.issued.iter().next().unwrap().1,"owner's value is immutably borrowed by r; owner is read-only while the borrow is live"),("borrow.end",call("consume"),"This borrow ends when consume returns")] {
                        for (tail,live) in [("",true),(". This moves owner",false),(" with another's last use here",false)] {
                            probe(tag,o,&[],at,None,&format!("{text}{tail}."),live);
                        }
                    }
                    probe(
                        "borrow.end",
                        o,
                        &[],
                        call("consume"),
                        None,
                        "This borrow ends when restored returns.",
                        false,
                    );
                }
                _ => unreachable!(),
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
