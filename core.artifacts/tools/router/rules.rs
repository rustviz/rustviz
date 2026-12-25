// Appended to a scratch copy of the repository's tests/page/mod.rs.
// This feeds archived renders through the very same reader and rules.
// The tests and the runner never execute the example program.
pub fn saved() {
    use std::io::BufRead;

    let damage = std::env::args().nth(1).as_deref() == Some("damage");
    let all = std::env::var_os("RV_ALL_DAMAGE").is_some();
    for line in std::io::stdin().lock().lines() {
        let mut j: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let name = j["name"].as_str().unwrap().to_string();
        let src = j["source"].as_str().unwrap().to_string();
        let bodies = j["rustc"]
            .as_array()
            .unwrap()
            .iter()
            .map(|raw| rustc::Body::read(raw, &src))
            .collect();
        let render = Render {
            code: j["code"].as_str().unwrap().into(),
            timeline: j["timeline"].as_str().unwrap().into(),
            marks: j["marks"].take(),
            warnings: vec![],
        };
        let p = Program::read(
            &name,
            src.lines().map(str::to_owned).collect(),
            render,
            Rc::new(bodies),
            Rc::new(list::Positions::read(&j["witnesses"])),
            Rc::default(),
        )
        .unwrap();
        let present = form::RULES.iter().filter(|r| r.name == "mark-omitted");
        let selected: Vec<_> = match std::env::args().nth(2).as_deref() {
            None => arrows::RULES.iter().chain(present).collect(),
            Some("drawing") => [form::RULES, shape::RULES, arrows::RULES, texts::RULES].into_iter().flatten().collect(),
            Some("routes") => [values::RULES, events::RULES, ways::RULES].into_iter().flatten().collect(),
            Some(s) => panic!("unknown suite {s}"),
        };
        let findings: Vec<_> = selected.iter().copied()
            .flat_map(|r| check(&p, std::slice::from_ref(r)))
            .collect();
        let issues: Vec<_> = findings
            .iter()
            .map(|row| (row.rule, &row.mark, &row.message))
            .collect();
        let mut crossings = vec![];
        for row in findings.iter().filter(|r| r.rule == "arrow-along-line") {
            let arrow = p
                .page
                .arrows
                .iter()
                .find(|a| a.said.id == row.mark)
                .unwrap();
            for stroke in &p.page.strokes {
                for &s in &arrow.shaft {
                    if (s.0.1 - s.1.1).abs() < 1.0 {
                        continue;
                    }
                    for t in stroke.segments().filter(|t| read::gap(s, *t) < 3.5) {
                        crossings.push((&row.mark, &stroke.said.id, s, t));
                    }
                }
            }
        }
        let mut trials = vec![];
        if damage {
            for d in damage::DAMAGES {
                let Some(r) = selected.iter().copied().find(|r| r.name == d.rule) else {
                    continue;
                };
                let spots = (d.hurt)(&p);
                for (i, apply) in spots
                    .iter()
                    .enumerate()
                    .step_by(if all { 1 } else { spots.len().div_ceil(3).max(1) })
                {
                    let mut changed = p.render.clone();
                    apply(&mut changed);
                    assert!(changed != p.render, "{} {} unchanged", name, d.what);
                    let q = p.with(changed).unwrap();
                    let noticed = check(&q, std::slice::from_ref(r))
                        .iter()
                        .any(|row| !findings.contains(row));
                    trials.push((d.rule, d.what, i, noticed));
                }
            }
        }
        let rules: Vec<_> = selected.iter().map(|r| r.name).collect();
        let hops = p.page.arrows.iter().map(|a| a.arches.len()).sum::<usize>();
        let n = p.page.arrows.len();
        println!(
            "{}",
            serde_json::json!({"name":name,"arrows":n,"hops":hops,"rules":rules,"issues":issues,"trials":trials,"crossings":crossings})
        );
    }
}
