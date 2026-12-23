//! What is wrong with the drawing today: `known.tsv`. A line is a rule, a
//! program, a mark, how many of it, and the cause.
//!
//! Most lines are one mark of one program. A finding that has no line fails,
//! and so does a line whose finding is gone.
//!
//! A flaw that many programs share is one line with the program `*`, and says
//! how many marks have it in all programs together: one more fails, and so
//! does one less, so that what is fixed stays fixed. `every`: each program
//! has it once. With the mark `*` too it is the rule's every finding that has
//! no line of its own: for one cause in very many places.
//!
//! `DRAWING_TIDY=1` takes off the list what is gone and lowers what is less.
//! It never adds anything: a new flaw is written down by whoever knows why.

use super::{Row, Rule};
use std::collections::{BTreeMap, BTreeSet};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/page/known.tsv");

#[derive(Clone, Copy, PartialEq)]
enum Many { Count(usize), Every }

struct Line { rule: String, program: String, mark: String, many: Many, cause: String }

fn lines(text: &str) -> Vec<Line> {
    let mut seen = BTreeSet::new();
    text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|line| {
        let f: Vec<&str> = line.split('\t').collect();
        let [rule, program, mark, many, cause] = f[..] else { panic!("known.tsv: not five fields: {line:?}") };
        assert!(!cause.trim().is_empty(), "known.tsv: no cause: {line:?}");
        assert!(seen.insert((rule, program, mark)), "known.tsv: listed twice: {line:?}");
        let many = if many == "every" { Many::Every } else { Many::Count(many.parse().unwrap_or_else(|_| panic!("known.tsv: how many? {line:?}"))) };
        assert!(program == "*" || many == Many::Count(1), "known.tsv: one mark of one program is one: {line:?}");
        Line { rule: rule.into(), program: program.into(), mark: mark.into(), many, cause: cause.into() }
    }).collect()
}

/// Every line names a rule there is.
pub fn names_rules(rules: &[&str]) {
    let lost: Vec<String> = lines(include_str!("known.tsv")).into_iter().filter(|l| !rules.contains(&l.rule.as_str())).map(|l| l.rule).collect();
    assert!(lost.is_empty(), "known.tsv names rules that don't exist: {lost:?}");
}

/// What differs between the findings and a list's lines of `rules`.
/// (`whole`: every program was checked.)
pub fn differs(list: &str, rules: &[&str], programs: &[String], whole: bool, rows: &[Row]) -> Vec<String> {
    let checked: BTreeSet<&str> = programs.iter().map(String::as_str).collect();
    let ours: Vec<Line> = lines(list).into_iter().filter(|l| rules.contains(&l.rule.as_str())).collect();
    let listed: BTreeSet<(&str, &str, &str)> = ours.iter().map(|l| (l.rule.as_str(), l.program.as_str(), l.mark.as_str())).collect();
    let mut shared: BTreeMap<(&str, &str), Vec<&Row>> = BTreeMap::new();
    let mut now = BTreeSet::new();
    let mut out = Vec::new();
    for r in rows {
        if listed.contains(&(r.rule, &r.program, &r.mark)) { now.insert((r.rule, r.program.as_str(), r.mark.as_str())); }
        else if let Some(mark) = [r.mark.as_str(), "*"].into_iter().find(|m| listed.contains(&(r.rule, "*", m))) { shared.entry((r.rule, mark)).or_default().push(r); }
        else { out.push(format!("NEW  {}  {}  {}  {}", r.rule, r.program, r.mark, r.message)); }
    }
    for l in &ours {
        let (rule, program, mark) = (l.rule.as_str(), l.program.as_str(), l.mark.as_str());
        if program != "*" {
            if checked.contains(program) && !now.contains(&(rule, program, mark)) { out.push(format!("GONE {rule}  {program}  {mark}")); }
            continue;
        }
        let here = shared.get(&(rule, mark)).map_or(&[][..], Vec::as_slice);
        let most = match l.many { Many::Count(n) => n, Many::Every => programs.len() };
        if here.len() > most {
            let some: Vec<String> = here.iter().take(5).map(|r| format!("{} {}", r.program, r.message)).collect();
            out.push(format!("NEW  {rule}  *  {mark}: {} of them, {most} are known. Some: {}", here.len(), some.join(" | ")));
        } else if whole && here.is_empty() { out.push(format!("GONE {rule}  *  {mark}")); }
        else if whole && here.len() < most { out.push(format!("LESS {rule}  *  {mark}: {} of them, {most} are known", here.len())); }
    }
    out
}

/// The list without what is gone, and with lower numbers where there is less.
fn tidied(list: &str, differs: &[String]) -> String {
    let less: BTreeMap<String, &str> = differs.iter().filter_map(|d| {
        let (line, now) = d.strip_prefix("LESS ")?.rsplit_once(": ")?;
        Some((line.to_owned(), now.split(' ').next()?))
    }).collect();
    list.lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        let [rule, program, mark, _, cause] = f[..] else { return Some(format!("{l}\n")) };
        let key = format!("{rule}  {program}  {mark}");
        if differs.contains(&format!("GONE {key}")) { return None }
        Some(less.get(&key).map_or_else(|| format!("{l}\n"), |n| format!("{rule}\t{program}\t{mark}\t{n}\t{cause}\n")))
    }).collect()
}

pub fn compare(rules: &[Rule], programs: &[String], whole: bool, rows: &[Row]) {
    let names: Vec<&str> = rules.iter().map(|r| r.name).collect();
    let mut out = differs(include_str!("known.tsv"), &names, programs, whole, rows);
    if std::env::var_os("DRAWING_TIDY").is_some_and(|v| v == "1") {
        let now = tidied(&std::fs::read_to_string(FILE).unwrap(), &out);
        std::fs::write(FILE, now).unwrap();
        out.retain(|d| d.starts_with("NEW"));
    }
    eprintln!("{} programs, {} findings", programs.len(), rows.len());
    let broken: Vec<String> = rules.iter().filter(|r| out.iter().any(|o| o.split_whitespace().nth(1) == Some(r.name))).map(|r| format!("{}: {}", r.name, r.says)).collect();
    assert!(out.is_empty(), "{} differences from rustviz-lib/tests/page/known.tsv.\nNEW: a flaw this change makes. GONE, LESS: it is fixed; DRAWING_TIDY=1 takes it off the list.\n\n{}\n\n{}",
        out.len(), broken.join("\n"), out.join("\n"));
}

#[test]
fn a_flaw_that_comes_or_goes_is_noticed() {
    let list = "a\tp\tx\t1\twhy\nb\t*\tkind\t2\twhy\nc\t*\tall\tevery\twhy\n";
    let row = |rule, program: &str, mark: &str| Row { rule, program: program.into(), mark: mark.into(), message: "m".into() };
    let programs = ["p".to_owned(), "q".to_owned()];
    let good = vec![row("a", "p", "x"), row("b", "p", "kind"), row("b", "q", "kind"), row("c", "p", "all"), row("c", "q", "all")];
    let says = |whole, rows: &[Row]| differs(list, &["a", "b", "c"], &programs, whole, rows).iter().map(|d| d.split(' ').next().unwrap().to_owned() + " " + d.split_whitespace().nth(1).unwrap()).collect::<Vec<_>>();
    assert_eq!(says(true, &good), Vec::<String>::new());
    // The same flaw in another program, or on another mark, is another flaw.
    for (program, mark) in [("q", "x"), ("p", "y")] { assert_eq!(says(true, &[good.clone(), vec![row("a", program, mark)]].concat()), ["NEW a"]); }
    assert_eq!(says(true, &[good.clone(), vec![row("b", "p", "kind")]].concat()), ["NEW b"]);
    assert_eq!(says(true, &good[1..]), ["GONE a"]);
    assert_eq!(says(true, &[&good[..1], &good[2..]].concat()), ["LESS b"]);
    assert_eq!(says(true, &[&good[..1], &good[3..]].concat()), ["GONE b"]);
    assert_eq!(says(true, &good[..4]), ["LESS c"]);
    // All that a rule finds beside its other lines.
    let all = "a\t*\t*\t1\twhy\na\tp\tx\t1\twhy\n";
    let of = |rows: &[Row]| differs(all, &["a"], &programs, true, rows).len();
    assert_eq!([of(&[row("a", "p", "x"), row("a", "q", "y")]), of(&[row("a", "p", "x"), row("a", "p", "y"), row("a", "p", "z")]), of(&[row("a", "p", "x")])], [0, 1, 1]);
    // A part of the programs can't say that something is gone everywhere.
    assert_eq!(says(false, &good[..1]), Vec::<String>::new());
    assert_eq!(tidied(list, &differs(list, &["a", "b", "c"], &programs, true, &good[2..])), "b\t*\tkind\t1\twhy\nc\t*\tall\tevery\twhy\n");
}
