//! A jump in every place of every kind of test. The rows of the
//! ends are written down together with the program, before any page
//! exists. See 125-leaving-a-test.md for the rule.
use super::*;

const HELP: &str = "\
fn find() -> Option<String> { None }
fn wait() {}
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Header {
    While,
    Loop,
    WhileLet,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Test {
    Match,
    MatchStatement,
    IfLet,
    IfLetElse,
    ElseIfLet,
    /// The jump stands in the body itself, below no other test.
    Body,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Alone,
    InIf,
    InMatch,
}
#[derive(Clone, Copy, Debug)]
struct Shape {
    header: Header,
    test: Test,
    second: bool,
    way: Way,
    jump: &'static str,
    note: bool,
    one_line: bool,
}

#[derive(Default)]
struct Program {
    text: String,
    row: usize,
    one_line: bool,
    /// Rows where each tested value ends, in order of the calls.
    ends: Vec<Vec<usize>>,
}
impl Program {
    fn say(&mut self, words: &str) {
        self.text.push_str(words);
        if self.one_line {
            self.text.push(' ');
        } else {
            self.text.push('\n');
            self.row += 1;
        }
    }
    /// The row of the line written next.
    fn here(&self) -> usize {
        self.row
    }

    // Each open value ends at this jump. Return whether the
    // statements after the whole form can still be reached.
    fn jump(&mut self, shape: Shape, open: &[usize]) -> bool {
        if shape.note {
            self.say("let note = String::new();");
        }
        let word = format!("{};", shape.jump);
        match shape.way {
            Way::Alone => {
                for &k in open {
                    let row = self.here();
                    self.ends[k].push(row);
                }
                self.say(&word);
                false
            }
            Way::InIf => {
                self.say("if leave {");
                for &k in open {
                    let row = self.here();
                    self.ends[k].push(row);
                }
                self.say(&word);
                self.say("}");
                self.say("wait();");
                true
            }
            Way::InMatch => {
                let inner = self.ends.len();
                self.ends.push(vec![]);
                self.say("match find() {");
                self.say("None => {");
                let row = self.here();
                for &k in open.iter().chain([&inner]) {
                    self.ends[k].push(row);
                }
                self.say(&word);
                self.say("}");
                self.say("_ => {}");
                let row = self.here();
                self.ends[inner].push(row);
                self.say("}");
                true
            }
        }
    }

    fn arm(&mut self, shape: Shape, here: bool, open: &[usize]) -> bool {
        if here {
            self.jump(shape, open)
        } else {
            self.say("wait();");
            true
        }
    }

    fn write(shape: Shape, name: &str, first: usize) -> Self {
        let mut p = Self {
            row: first,
            one_line: shape.one_line,
            ..Self::default()
        };
        p.say(&format!("fn {name}(open: bool, leave: bool) {{"));
        let mut open = vec![];
        match shape.header {
            Header::While => p.say("while open {"),
            Header::Loop => p.say("loop {"),
            Header::WhileLet => {
                open.push(0);
                p.ends.push(vec![]);
                p.say("while let None = find() {");
            }
        }
        let mine = p.ends.len();
        let passed = match shape.test {
            Test::Body => p.jump(shape, &open),
            Test::Match | Test::MatchStatement => {
                p.ends.push(vec![]);
                let inside: Vec<_> = open.iter().copied().chain([mine]).collect();
                p.say("match find() {");
                p.say("None => {");
                let a = p.arm(shape, !shape.second, &inside);
                p.say("}");
                p.say("_ => {");
                let b = p.arm(shape, shape.second, &inside);
                p.say("}");
                if a || b {
                    let row = p.here();
                    p.ends[mine].push(row);
                }
                p.say(if shape.test == Test::Match { "}" } else { "};" });
                a || b
            }
            Test::IfLet | Test::IfLetElse | Test::ElseIfLet => {
                p.ends.push(vec![]);
                let inside: Vec<_> = open.iter().copied().chain([mine]).collect();
                if shape.test == Test::ElseIfLet {
                    p.say("if open {");
                    p.say("wait();");
                    p.say("} else if let None = find() {");
                } else {
                    p.say("if let None = find() {");
                }
                let a = p.arm(shape, !shape.second, &inside);
                let row = p.here();
                if a {
                    p.ends[mine].push(row);
                }
                // Without a match the value ends before the else.
                p.ends[mine].push(row);
                let b = if shape.test == Test::IfLet {
                    p.say("}");
                    true
                } else {
                    p.say("} else {");
                    let b = p.arm(shape, shape.second, &open);
                    p.say("}");
                    b
                };
                a || b || shape.test == Test::ElseIfLet
            }
        };
        if shape.header == Header::WhileLet {
            let row = p.here();
            if passed {
                p.ends[0].push(row);
            }
            p.ends[0].push(row);
        }
        p.say("}");
        p.say("}");
        if p.one_line {
            p.text.push('\n');
        }
        for rows in &mut p.ends {
            rows.sort();
        }
        p
    }
}

fn shapes() -> Vec<Shape> {
    let mut all = vec![];
    for header in [Header::While, Header::Loop, Header::WhileLet] {
        for test in [
            Test::Match,
            Test::MatchStatement,
            Test::IfLet,
            Test::IfLetElse,
            Test::ElseIfLet,
            Test::Body,
        ] {
            for second in [false, true] {
                if second && matches!(test, Test::IfLet | Test::Body) {
                    continue;
                }
                for way in [Way::Alone, Way::InIf, Way::InMatch] {
                    for jump in ["break", "continue"] {
                        for (note, one_line) in [(false, false), (true, false), (false, true)] {
                            all.push(Shape {
                                header,
                                test,
                                second,
                                way,
                                jump,
                                note,
                                one_line,
                            });
                        }
                    }
                }
            }
        }
    }
    all
}

#[test]
fn a_tested_value_ends_where_its_way_leaves_it() {
    let shapes: Vec<_> = shapes().into_iter().enumerate().collect();
    assert_eq!(shapes.len(), 540);
    let groups: Vec<_> = shapes.chunks(15).collect();
    let failures = side_by_side(&groups, |dir, group| {
        let mut source = HELP.to_owned();
        let mut programs = vec![];
        for &(i, shape) in group.iter() {
            let name = format!("way_{i}");
            let p = Program::write(shape, &name, source.lines().count() + 1);
            source.push_str(&p.text);
            programs.push((name, shape, p));
        }
        let name = format!("group_{}", group[0].0);
        let path = dir.join(format!("{name}.rs"));
        std::fs::write(&path, &source).unwrap();
        let mut failures = vec![];
        let checks = trace_path("checked", &name, &path);
        for (r, (name, shape, p)) in checks.iter().skip(2).zip(&programs) {
            assert_eq!(r["name"], *name);
            for part in ["written", "lowered", "values", "proof"] {
                if !r[part]["Err"].is_null() {
                    failures.push(format!("{shape:?} {part} {}\n{}", r[part]["Err"], p.text));
                }
            }
        }
        if !failures.is_empty() {
            return failures;
        }
        let page = output("page", &name, &path);
        let xml = page["timeline_panel"].as_str().unwrap();
        let tree = roxmltree::Document::parse(xml).unwrap();
        let mut crowded = vec![];
        for (r, (name, shape, p)) in checks.iter().skip(2).zip(&programs) {
            let entry = page["inventory"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["name"] == *name)
                .unwrap();
            if shape.one_line && entry["notice"] == "Crowded" {
                crowded.push(format!("{shape:?}"));
                continue;
            }
            if entry["drawn"] != true {
                failures.push(format!("{shape:?} {}\n{}", entry["notice"], p.text));
                continue;
            }
            let owner = r["owner"].to_string();
            let mut ends = vec![vec![]; p.ends.len()];
            for dot in tree.descendants().filter(|e| {
                e.attribute("data-rv-kind") == Some("dot")
                    && e.attribute("data-rv-body") == Some(&owner)
                    && e.attribute("data-tooltip-text")
                        == Some("The temporary holding the result of find is dropped here.")
            }) {
                let label = dot.attribute("data-rv-label").unwrap();
                let k = match label {
                    "find result" => 0,
                    "find result₂" => 1,
                    "find result₃" => 2,
                    _ => panic!("{label}"),
                };
                ends[k].push(
                    dot.attribute("data-rv-line")
                        .unwrap()
                        .parse::<usize>()
                        .unwrap(),
                );
            }
            for rows in &mut ends {
                rows.sort();
            }
            if ends != p.ends {
                failures.push(format!(
                    "{shape:?} predicted {:?}, page says {ends:?}\n{}",
                    p.ends, p.text
                ));
            }
        }
        // Sixteen actions fit on a row. The notice says so.
        failures.extend(crowded.into_iter().map(|c| format!("crowded {c}")));
        failures
    })
    .concat();
    let (crowded, failures): (Vec<_>, Vec<_>) = failures
        .into_iter()
        .partition(|f| f.starts_with("crowded "));
    assert_eq!(crowded.len(), 16);
    assert!(
        failures.is_empty(),
        "{} of 540\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// In on_one_line.rs the jump has its arm to itself and the other arm
// has actions. The loop's own arrow once counted as one of them.
#[test]
fn the_jumps_out_of_a_test_are_drawn() {
    for (name, functions) in [
        ("125/leaving_a_test", 6),
        ("125/on_one_line", 2),
        ("125/borrows_and_ends", 6),
    ] {
        let page = crate::page::draw(name);
        let all = page["inventory"].as_array().unwrap();
        let looked: Vec<_> = all.iter().filter(|e| e["drawn"] == true).collect();
        assert_eq!(looked.len(), all.len(), "{name} {all:?}");
        assert!(all.len() >= functions, "{name}");
    }
}
