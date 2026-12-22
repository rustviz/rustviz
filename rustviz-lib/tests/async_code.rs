//! RustViz doesn't draw what happens inside async code (README.md): not an
//! `async fn`'s parameters and body, nor the inside of an `async` block or
//! closure. The figure comes with one note that says so. What a block moves
//! or borrows belongs to the function around it and stays.
//!
//! What the outer function's figure must show is checked against rustc: each
//! program is compiled with a use of the variable added, which rustc accepts
//! or rejects with the error the figure's state implies.

mod common;

use rustviz_lib::Rustviz;
use std::{collections::BTreeSet, fs, path::Path, process::Command};

const NOTE: &str = "RustViz doesn't draw what happens inside async code.";

/// (a line added below this one, the error rustc gives, if any)
type Probe = (usize, &'static str, Option<&'static str>);

struct Case {
    name: &'static str,
    src: &'static str,
    /// The figure's columns: the variables written outside async code.
    columns: &'static [&'static str],
    /// The first and last line of each stretch of async code.
    inside: &'static [(usize, usize)],
    probes: &'static [Probe],
    /// (variable, line, words of a caption of its dots there)
    said: &'static [(&'static str, usize, &'static str)],
}

const CASES: &[Case] = &[
    Case {
        name: "parameter",
        src: "async fn shout(name: &str) -> String {
    let loud = name.to_uppercase();
    println!(\"{loud}\");
    loud
}

fn main() {
    let future = shout(\"ana\");
    drop(future);
}
",
        columns: &["future"],
        inside: &[(1, 5)],
        probes: &[(8, "let _ = &future;", None), (9, "let _ = &future;", Some("E0382"))],
        said: &[("future", 8, "future now holds a future."), ("future", 9, "moved")],
    },
    Case {
        name: "borrow_across_await",
        src: "async fn pause() {}

async fn run() {
    let mut note = String::from(\"a\");
    let view = &note;
    pause().await;
    println!(\"{view}\");
    note.push('b');
}

fn main() {
    drop(run());
}
",
        columns: &[],
        inside: &[(1, 1), (3, 9)],
        probes: &[(12, "drop(run());", None)],
        said: &[],
    },
    Case {
        name: "owned_parameter",
        src: "async fn send(text: String) -> usize {
    println!(\"{text}\");
    text.len()
}

fn main() {
    drop(send(String::from(\"a\")));
}
",
        columns: &[],
        inside: &[(1, 4)],
        probes: &[(7, "drop(send(String::new()));", None)],
        said: &[],
    },
    Case {
        name: "awaited_result",
        src: "async fn read() -> String {
    String::from(\"a\")
}

async fn run() {
    let line = read().await;
    println!(\"wait\");
    println!(\"{line}\");
}

fn main() {
    drop(run());
}
",
        columns: &[],
        inside: &[(1, 3), (5, 9)],
        probes: &[(12, "drop(run());", None)],
        said: &[],
    },
    Case {
        name: "block_that_moves",
        src: "fn main() {
    let s = String::from(\"a\");
    let n = 2;
    let task = async move {
        let t = s;
        println!(\"{t}{n}\");
    };
    println!(\"{n}\");
    drop(task);
}
",
        columns: &["s", "n", "task"],
        inside: &[(5, 6)],
        probes: &[
            (3, "let _ = &s;", None),
            (7, "let _ = &s;", Some("E0382")),
            (7, "let _ = &n;", None),
            (8, "let _ = &task;", None),
            (9, "let _ = &task;", Some("E0382")),
        ],
        said: &[("s", 4, "moved"), ("n", 4, "copies the value in n"), ("task", 9, "moved")],
    },
    Case {
        name: "block_that_borrows",
        src: "fn main() {
    let mut s = String::from(\"a\");
    let task = async {
        let r = &s;
        println!(\"{r}\");
    };
    println!(\"{s}\");
    drop(task);
    s.push('b');
}
",
        columns: &["s", "task"],
        inside: &[(4, 5)],
        probes: &[
            (6, "let _ = &s;", None),
            (6, "s.push('c');", Some("E0502")),
            (7, "s.push('c');", Some("E0502")),
            (8, "s.push('c');", None),
        ],
        said: &[("s", 3, "immutable borrow of s starts"), ("s", 8, "immutable borrow of s ends")],
    },
    Case {
        name: "method_that_takes",
        src: "struct P { name: String }
impl P {
    async fn show(&mut self, extra: String) -> usize {
        self.name.push_str(&extra);
        self.name.len()
    }
}
fn main() {
    let mut p = P { name: String::from(\"a\") };
    let e = String::from(\"b\");
    let f = p.show(e);
    drop(f);
    println!(\"{}\", p.name);
}
",
        columns: &["p", "p.name", "e", "f"],
        inside: &[(3, 6)],
        probes: &[
            (10, "let _ = (&p, &e);", None),
            (11, "let _ = &e;", Some("E0382")),
            (11, "let _ = &p.name;", Some("E0502")),
            (12, "let _ = &mut p;", None),
        ],
        said: &[
            ("e", 11, "moved into show"),
            ("f", 11, "f now holds show’s future. If it runs to completion, it drops the value passed as extra."),
            ("p", 12, "mutable borrow of p ends"),
        ],
    },
    // Each `?` in an async body leaves it early; that has no mark either.
    Case {
        name: "question_marks",
        src: "async fn read(text: &str) -> Result<i32, std::num::ParseIntError> {
    let number = text.trim().parse::<i32>()?;
    Ok(number)
}
async fn add(left: String, right: String) -> Result<i32, std::num::ParseIntError> {
    let a = read(&left).await?;
    drop(left);
    let b = read(&right).await?;
    Ok(a + b)
}
fn main() {
    let left = String::from(\"1\");
    let sum = add(left, String::from(\"2\"));
    drop(sum);
}
",
        columns: &["left", "sum"],
        inside: &[(1, 10)],
        probes: &[(12, "let _ = &left;", None), (13, "let _ = &left;", Some("E0382")), (13, "let _ = &sum;", None)],
        said: &[("left", 13, "moved into add"), ("sum", 14, "moved into drop")],
    },
    Case {
        name: "closure_that_borrows",
        src: "fn main() {
    let mut s = String::from(\"a\");
    let show = async |k: usize| {
        let n = s.len() + k;
        println!(\"{n}\");
    };
    drop(show(1));
    drop(show);
    s.push('b');
}
",
        columns: &["s", "show"],
        inside: &[(4, 5)],
        probes: &[
            (6, "s.push('c');", Some("E0502")),
            (7, "s.push('c');", Some("E0502")),
            (8, "s.push('c');", None),
        ],
        said: &[("s", 3, "immutable borrow of s starts"), ("s", 8, "immutable borrow of s ends")],
    },
];

fn render(src: &str) -> Rustviz {
    std::env::set_var("RV_RUNNER", "local");
    std::env::remove_var("RV3_TOOLTIP_V2");
    Rustviz::new(src).unwrap_or_else(|e| panic!("{src}\n{e}"))
}

/// The error code rustc gives `src` with `line` added below line `at`.
fn rustc(dir: &Path, src: &str, at: usize, line: &str) -> Option<String> {
    let mut lines: Vec<_> = src.lines().collect();
    lines.insert(at, line);
    let file = dir.join("probe.rs");
    fs::write(&file, lines.join("\n")).unwrap();
    let out = Command::new("rustc")
        .args(["--edition=2024", "--crate-type=bin", "--emit=metadata", "--error-format=json", "--out-dir"])
        .arg(dir)
        .arg(&file)
        .output()
        .unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    let codes: BTreeSet<_> = stderr.lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .filter(|d| d["level"] == "error")
        .filter_map(|d| d["code"]["code"].as_str().map(str::to_owned))
        .collect();
    assert!(codes.len() == usize::from(!out.status.success()), "{line}: {stderr}");
    codes.into_iter().next()
}

/// The variable a mark or header is about, without RustViz's `@` suffix.
fn var<'a>(n: &roxmltree::Node<'a, '_>) -> Option<&'a str> {
    n.attribute("data-rv-var")?.split('@').next()
}

#[test]
fn only_the_outside_of_async_code_is_drawn() {
    let dir = tempfile::tempdir().unwrap();
    for case in CASES {
        let name = case.name;
        for &(at, line, error) in case.probes {
            assert_eq!(rustc(dir.path(), case.src, at, line).as_deref(), error, "{name}: {line} below line {at}");
        }
        let rv = render(case.src);
        let (timeline, code) = (rv.timeline_panel_string(), rv.code_panel_string());
        let doc = roxmltree::Document::parse(&timeline).unwrap();
        let mut headers: Vec<_> = doc.descendants()
            .filter(|n| n.attribute("data-rv-kind") == Some("header")).filter_map(|n| var(&n)).collect();
        headers.sort();
        let mut columns = case.columns.to_vec();
        columns.sort();
        assert_eq!(headers, columns, "{name}: one column for each outer variable");
        assert_eq!(rv.notes(), [NOTE], "{name}");
        assert!(rv.warnings().is_empty(), "{name}: {:?}", rv.warnings());
        for n in doc.descendants() {
            let Some(line) = n.attribute("data-rv-line").and_then(|l| l.parse::<usize>().ok()) else { continue };
            // An outer variable's line may run past the block; nothing starts,
            // ends or happens there.
            if matches!(n.attribute("data-rv-kind"), Some("line" | "branch_line" | "bracket")) { continue }
            assert!(!case.inside.iter().any(|&(a, b)| (a..=b).contains(&line)),
                "{name}: a mark inside async code, line {line}: {n:?}");
        }
        for svg in [&timeline, &code] {
            assert!(!svg.contains("polling"), "{name}: words about the inside");
        }
        for &(v, line, words) in case.said {
            let text: Vec<_> = doc.descendants()
                .filter(|n| n.attribute("data-rv-kind") == Some("dot") && var(n) == Some(v)
                    && n.attribute("data-rv-line") == Some(&line.to_string()))
                .filter_map(|n| n.attribute("data-tooltip-text")).collect();
            assert!(text.iter().any(|t| t.contains(words)), "{name}: {v}, line {line}: {text:?}");
        }
        let (contradicted, _) = common::oracle::denials::check(case.src, &timeline, &code);
        assert!(contradicted.is_empty(), "{name}: {contradicted:?}");
    }
}

/// A fn written inside async code is an ordinary fn, so it is drawn.
#[test]
fn a_fn_inside_async_code_is_drawn() {
    let rv = render("async fn run() {
    fn plain(s: String) -> usize { s.len() }
    let n = plain(String::from(\"a\"));
    println!(\"{n}\");
}
fn main() { drop(run()); }
");
    assert_eq!(rv.notes(), [NOTE]);
    let timeline = rv.timeline_panel_string();
    let doc = roxmltree::Document::parse(&timeline).unwrap();
    let headers: Vec<_> = doc.descendants()
        .filter(|n| n.attribute("data-rv-kind") == Some("header")).filter_map(|n| var(&n)).collect();
    assert_eq!(headers, ["s"]);
}

/// No note without async code in the shown source, and the author's markers
/// work on an `async fn`.
#[test]
fn the_note_is_about_the_shown_source() {
    let main = "fn main() {\n    let s = String::from(\"a\");\n    drop(s);\n}\n";
    assert!(render(main).notes().is_empty());
    let hidden = render(&format!("async fn gone(s: String) -> usize {{ // rustviz: hide\n    s.len()\n}}\n{main}"));
    assert!(hidden.notes().is_empty());
    assert!(!hidden.code_panel_string().contains("gone") && hidden.code_panel_string().contains("main"));
    let skipped = render(&format!("async fn kept(s: String) -> usize {{ // rustviz: skip\n    s.len()\n}}\n{main}"));
    assert!(skipped.notes().is_empty() && skipped.code_panel_string().contains("kept"));
}
