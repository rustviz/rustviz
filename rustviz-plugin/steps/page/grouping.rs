//! Put two pairs around one expression at a time. Ask rustc about
//! each new break, independently of either source map used for drawing.
use super::super::{compiler_errors, output, trace_path};
use super::{last_tracks, marks, read_joins, Document};

enum Use {
    Value,
    DiscardCopy,
    Return,
}

struct Case {
    usage: Use,
    source: &'static str,
    marked: &'static str,
    names: &'static str,
    operation: &'static str,
    outer: &'static [&'static str],
}

impl Case {
    fn run(&self) {
        let [left, expr, right] = self
            .marked
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        assert!(!expr.contains('\n'));
        let pattern = self.marked.replace('|', "");
        assert_eq!(self.source.matches(&pattern).count(), 1, "{pattern}");
        let (before, after) = self.source.split_once(&pattern).unwrap();
        let before = format!("{before}{left}");
        let after = format!("{right}{after}");
        let center = before.matches('\n').count() + 3;
        let group = ["(", "(", expr, ")", ")"].map(str::to_owned);
        let program = |lines: &[String]| format!("{before}{}{after}", lines.join("\n"));
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let path = dir.path().join("groups.rs");
        // Compare occurrences in order, including ones with the same
        // kind on the same original line. The operand finishes
        // inside the pairs. Its consumer can follow both pairs.
        let events = |src: &str| {
            std::fs::write(&path, src).unwrap();
            trace_path("checked", "groups", &path)
                .iter()
                .filter_map(|r| r["values"]["Ok"]["events"].as_array())
                .flatten()
                .map(|e| {
                    (
                        e["row"].as_u64().unwrap() as usize,
                        e["op"].as_str().unwrap().to_owned(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let plain = events(self.source);
        let grouped = events(&program(&group));
        let original = plain
            .iter()
            .filter_map(|(row, op)| (*row == center - 2).then_some(op.as_str()))
            .collect::<Vec<_>>();
        let inner = original.strip_suffix(self.outer).unwrap();
        assert!(inner.contains(&self.operation), "{pattern} {original:?}");
        let expected = inner
            .iter()
            .map(|&op| (center, op))
            .chain(self.outer.iter().map(|&op| (center + 2, op)))
            .collect::<Vec<_>>();
        let observed = grouped
            .iter()
            .filter(|(row, _)| (center - 2..=center + 2).contains(row))
            .map(|(row, op)| (*row, op.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(observed, expected, "{pattern}");
        let page = output("page", "groups", &path);
        let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let joins = read_joins(&doc, &last_tracks(&code));

        for i in 1..=4 {
            let row = center + i - 2;
            let accepts = |access: &str| {
                let mut lines = group.clone();
                let edit = format!("let _ = {access};");
                if i <= 2 {
                    // Just before this operand.
                    lines[i].insert_str(0, &format!("{{ {edit} "));
                    lines[4 - i].push_str(" }");
                } else if matches!(self.usage, Use::DiscardCopy) {
                    // A discarded copy must stay discarded. A tuple
                    // would use this reference again at assembly.
                    lines[4 - i].push('{');
                    lines[i].insert_str(0, &format!("; {edit} }}"));
                } else {
                    // The original value still goes to its consumer.
                    // After a return the added operand is unreachable.
                    lines[i] = format!(", {{ {edit} }})");
                    if matches!(self.usage, Use::Value) {
                        lines[i].push_str(".0");
                    }
                }
                let errors = compiler_errors(&program(&lines));
                for e in &errors {
                    let code = e["code"]["code"].as_str();
                    assert!(
                        matches!(
                            code,
                            Some("E0381" | "E0382" | "E0502" | "E0505" | "E0506" | "E0596")
                        ) && e["spans"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|s| s["line_start"] == row),
                        "{pattern} L{row} {access} {e}"
                    );
                }
                errors.is_empty()
            };

            assert!(accepts("()"), "invalid control at L{row} in {pattern}");
            let mut names: std::collections::BTreeSet<_> = self.names.split_whitespace().collect();
            for &(_, name, shape, faded) in joins.iter().filter(|j| j.0 == row) {
                if !names.remove(name) {
                    // A let can already have a receipt above its semicolon.
                    assert!(
                        faded
                            && marks(&doc, "scope")
                                .any(|m| m.attribute("data-rv-label") == Some(name)),
                        "extra line for {name} at L{row} in {pattern}"
                    );
                    continue;
                }
                let answer = (
                    accepts(&format!("&{name}")),
                    accepts(&format!("&mut {name}")),
                );
                assert_eq!(
                    answer != shape,
                    faded,
                    "{pattern} L{row} {name} {answer:?} {shape:?}"
                );
            }
            assert!(
                names.is_empty(),
                "no line for {names:?} at L{row} in {pattern}"
            );
        }
    }
}

#[test]
fn grouping_separates_the_operand_from_its_consumer() {
    macro_rules! group {
        ($file:literal, $marked:literal, $names:literal, $operation:literal $(, $outer:literal)*) => {
            Case {
                usage: Use::Value,
                outer: &[$($outer),*],
                source: include_str!(concat!("../", $file, ".rs")),
                marked: $marked,
                names: $names,
                operation: $operation,
            }
        };
    }
    let cases = [
        group!(
            "2/results",
            "fn id(s: String) -> String {\n    |s|",
            "s",
            "Return"
        ),
        group!("7/numbers", "    |-0.25|", "x y", "Return"),
        group!("8/tails", "let e = |{}|;", "a b d", "Write"),
        group!("9/contributions", "    |a + b|;", "a b", "Compute"),
        group!("9/arithmetic", "let b = (|a + 1|)", "n d a", "Compute"),
        group!(
            "9/assignments",
            "x -= |d|;",
            "x d",
            "Read",
            "Read",
            "Compute",
            "Write"
        ),
        group!(
            "10/expiry",
            "let r = |&x|;\n    let y = x;",
            "x next",
            "Borrow",
            "Inspect"
        ),
        group!("10/expiry", "let y = |x|;", "x next r", "Read"),
        group!("10/expiry", "let q = |r|;", "x next r", "Read", "Inspect"),
        Case {
            usage: Use::DiscardCopy,
            ..group!("11/holders", "\n    |q|;\n}", "x r q", "Read")
        },
        group!("11/arguments", "see(|r|, {", "x r", "Read"),
        group!("11/arguments", "see(|&x|, {", "x", "Borrow"),
        group!("11/returns", "    |inspect(r)|\n}", "x r", "Complete"),
        group!("11/methods", "let size = |s.len()|;", "s", "Complete"),
        group!(
            "11/methods",
            "s = |s.clone()|;",
            "s size",
            "Complete",
            "Drop",
            "Write"
        ),
        group!(
            "12/formatting",
            r#"x = |format!("new {x}")|;"#,
            "x",
            "Complete",
            "Drop",
            "Write"
        ),
        group!("12/printing", r#"    |print!("{s}")|;"#, "s n", "Complete"),
        group!("13/parcels", "    |Box::new(p)|", "p", "Call"),
        group!(
            "13/parcels",
            "bag = |Vec::new()|;",
            "p next bag boxed r last",
            "Call",
            "Drop",
            "Write"
        ),
        group!(
            "14/replace_whole",
            "p = |(a, b)|;",
            "p a b r",
            "Read",
            "Drop",
            "Build",
            "Write"
        ),
        group!(
            "14/replace_whole",
            "p = |Pair(a, b)|;",
            "p a b r",
            "Build",
            "Drop",
            "Write"
        ),
        group!("14/replace_whole", "let p = |Some(a)|;", "a", "Build"),
        group!(
            "14/variants",
            "Some(|Message::Order { copies: 2, name }|)",
            "name",
            "Build",
            "Build",
            "Return"
        ),
        group!(
            "14/variants",
            "item = |None|;",
            "item old",
            "Build",
            "Drop",
            "Write"
        ),
        group!(
            "15/empty_vectors",
            "bag = |vec![]|;\n    let fresh",
            "bag old",
            "Build",
            "Drop",
            "Write"
        ),
        group!("15/joins", "\n    name = |name|\n", "name", "Read", "Write"),
        group!("15/joins", "return |name|;", "name day", "Return"),
        Case {
            usage: Use::Return,
            ..group!("15/joins", "|return name|;", "name day", "Return")
        },
    ];
    std::thread::scope(|s| {
        for group in cases.chunks(cases.len().div_ceil(8)) {
            s.spawn(move || {
                for case in group {
                    case.run();
                }
            });
        }
    });
}
