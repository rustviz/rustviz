//! One statement, first on the page without it and then in the
//! program handed to rustc. See 121-positions.md for the predictions.
use super::*;
use std::fmt::Write;

mod reads;

const HELP: &str = "\
fn read_book(book: &String) {}
fn change_book(book: &mut String) {}
fn take_book(book: String) {}
fn copy_number(page: i32) {}
fn show_number(page: &i32) {}
fn change_number(page: &mut i32) {}
fn wait() {}
";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Before,
    Test,
    Top,
    Leaving,
    UnreachableBreak,
    Stayed,
    Skipping,
    UnreachableContinue,
    StayedAgain,
    Bottom,
    After,
}
use Place::*;
impl Place {
    fn unreachable(self) -> bool {
        matches!(self, UnreachableBreak | UnreachableContinue)
    }
    fn name(self) -> &'static str {
        match self {
            Before => "before_the_loop",
            Test => "in_the_test",
            Top => "at_the_top",
            Leaving => "before_break",
            UnreachableBreak => "beyond_break",
            Stayed => "after_the_break_arm",
            Skipping => "before_continue",
            UnreachableContinue => "beyond_continue",
            StayedAgain => "after_the_continue_arm",
            Bottom => "at_the_end",
            After => "after_the_loop",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    Read,
    Borrow,
    Change,
    Move,
    Replace,
}
use Use::*;
impl Use {
    fn statement(self) -> &'static str {
        match self {
            Read => "copy_number(page);",
            Borrow => "read_book(&book);",
            Change => "change_book(&mut book);",
            Move => "take_book(book);",
            Replace => "book = String::new();",
        }
    }
    fn question(self) -> &'static str {
        match self {
            Read | Borrow => "read",
            Change => "exclusive",
            Move => "take",
            Replace => "assign",
        }
    }
    fn event(self) -> &'static str {
        match self {
            Read | Move => "Read",
            Borrow | Change => "Borrow",
            Replace => "Write",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Read => "read",
            Borrow => "borrow",
            Change => "borrow_mutably",
            Move => "move",
            Replace => "replace",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    Free,
    Refill,
    Held { until: Place, exclusive: bool },
}
use Plan::*;
impl Plan {
    fn name(self) -> String {
        match self {
            Free => "owned".into(),
            Refill => "replaced".into(),
            Held { until, exclusive } => {
                let kind = if exclusive { "mutable" } else { "shared" };
                format!("{kind}_use_{}", until.name())
            }
        }
    }

    // No histories or event dates enter this prediction.
    fn permits(self, at: Place, action: Use) -> bool {
        if at.unreachable() {
            return true;
        }
        if let Held { until, exclusive } = self {
            let needed = until == After || !matches!(at, Leaving | After);
            if needed {
                return !exclusive && matches!(action, Read | Borrow);
            }
        }
        action != Move
            || matches!(at, Before | Leaving | After)
            || self == Refill && matches!(at, StayedAgain | Bottom)
    }
}

struct Source {
    text: String,
    places: BTreeMap<Place, usize>,
}
impl Source {
    // wait() separates the questions and has no operand. The body
    // of the test also has a statement boundary of its own.
    fn new(test: bool, plan: Plan, number: bool) -> Self {
        let param = if number { "page: i32" } else { "book: String" };
        let mut text = format!("(mut {param}, again: bool, finish: bool, skip: bool) {{\n");
        let mut places = BTreeMap::new();
        let subject = if number { "page" } else { "book" };
        if let Held { exclusive, .. } = plan {
            let by = if exclusive { "&mut " } else { "&" };
            writeln!(text, "    let held = {by}{subject};").unwrap();
        }
        let mut ask = |text: &mut String, at, indent| {
            let pad = "    ".repeat(indent);
            if let Held { until, exclusive } = plan {
                if until == at && at != After {
                    let read = match (number, exclusive) {
                        (true, true) => "change_number",
                        (true, false) => "show_number",
                        (false, true) => "change_book",
                        (false, false) => "read_book",
                    };
                    writeln!(text, "{pad}{read}(held);").unwrap();
                }
            }
            places.insert(at, text.len());
            writeln!(text, "{pad}wait();").unwrap();
        };
        ask(&mut text, Before, 1);
        if test {
            text.push_str("    while {\n");
            ask(&mut text, Test, 2);
            text.push_str("        again\n    } {\n");
        } else {
            text.push_str("    loop {\n");
        }
        ask(&mut text, Top, 2);
        text.push_str("        if finish {\n");
        ask(&mut text, Leaving, 3);
        text.push_str("            break;\n");
        ask(&mut text, UnreachableBreak, 3);
        text.push_str("        }\n");
        ask(&mut text, Stayed, 2);
        text.push_str("        if skip {\n");
        ask(&mut text, Skipping, 3);
        text.push_str("            continue;\n");
        ask(&mut text, UnreachableContinue, 3);
        text.push_str("        }\n");
        ask(&mut text, StayedAgain, 2);
        ask(&mut text, Bottom, 2);
        if plan == Refill {
            text.push_str(if number {
                "        page = 1;\n"
            } else {
                "        book = String::new();\n"
            });
        }
        text.push_str("    }\n");
        ask(&mut text, After, 1);
        if let Held {
            until: After,
            exclusive,
        } = plan
        {
            text.push_str(match (number, exclusive) {
                (true, true) => "    change_number(held);\n",
                (true, false) => "    show_number(held);\n",
                (false, true) => "    change_book(held);\n",
                (false, false) => "    read_book(held);\n",
            });
        }
        text.push_str("}\n");
        Self { text, places }
    }
}

fn checked_pages(dir: &Path, name: &str, text: &str) -> Vec<Value> {
    let path = dir.join(format!("{name}.rs"));
    std::fs::write(&path, text).unwrap();
    let checks = trace_path("checked", name, &path);
    for check in &checks {
        let what = &check["name"];
        assert_eq!(
            check["decision"], "Inside",
            "{what} in {name}: {:?} {:?}",
            check["written"]["Err"], check["lowered"]["Err"]
        );
        assert!(
            check["proof"]["Err"].is_null() && check["values"]["Err"].is_null(),
            "{what} in {name}: {:?} {:?}",
            check["values"]["Err"],
            check["proof"]["Err"]
        );
    }
    let picture = output("page", name, &path);
    let inventory = picture["inventory"].as_array().unwrap();
    assert_eq!(checks.len(), inventory.len());
    for (c, p) in checks.iter().zip(inventory) {
        assert_eq!(p["name"], c["name"]);
        assert_eq!(p["drawn"], true, "{} in {name}: {p}", c["name"]);
    }
    checks
}

fn visits(r: &Value) -> impl Iterator<Item = &Value> {
    r["values"]["Ok"]["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| &w["value"])
}

fn answer(r: &Value, row: usize, action: Use) -> Option<bool> {
    let mut agreed = None;
    for v in visits(r) {
        for g in v["gaps"].as_array().unwrap() {
            if !g["inline"].is_null()
                || row < g["first"].as_u64().unwrap() as usize
                || row > g["last"].as_u64().unwrap() as usize
            {
                continue;
            }
            // The first parameter is visible at every proposed edit.
            assert!(g["active"].is_null() || g["active"][0] == 0);
            let vote = g["slots"][0][action.question()].as_bool().unwrap();
            assert_eq!(
                *agreed.get_or_insert(vote),
                vote,
                "different answers on L{row}"
            );
        }
    }
    agreed
}

fn line(source: &str) -> usize {
    1 + source.bytes().filter(|&c| c == b'\n').count()
}

#[derive(Debug)]
struct Case {
    name: String,
    text: String,
    row: usize,
    at: Place,
    action: Use,
    allowed: bool,
}

// Ask the page before making any edits. Then compile one independent
// function per change, including the statements on unreachable rows.
fn cases(dir: &Path, test: bool, plan: Plan) -> Vec<Case> {
    let mut forms = Vec::new();
    let mut original = HELP.to_owned();
    for number in [false, true] {
        let body = Source::new(test, plan, number);
        let subject = if number { "number" } else { "book" };
        forms.push((format!("check_{subject}"), line(&original), body));
        let (name, _, body) = forms.last().unwrap();
        write!(original, "fn {name}{}", body.text).unwrap();
    }
    let heading = if test { "while" } else { "loop" };
    let context = format!("{heading}_{}", plan.name());
    let checks = checked_pages(dir, &context, &original);
    let mut batch = HELP.to_owned();
    let mut pending = BTreeMap::new();
    for (name, first, body) in forms {
        let r = checks.iter().find(|r| r["name"] == name).unwrap();
        for (&at, &byte) in &body.places {
            let before = &body.text[..byte];
            let row = line(before);
            for action in [Read, Borrow, Change, Move, Replace] {
                if (name == "check_number") != (action == Read) {
                    continue;
                }
                let allowed = plan.permits(at, action);
                let prediction = answer(r, first + row - 1, action);
                let caption = format!("{}_{}_{}", action.name(), at.name(), context);
                assert_eq!(
                    prediction,
                    (!at.unreachable()).then_some(allowed),
                    "{caption} on L{}, page says {prediction:?}, predicted {allowed}",
                    first + row - 1
                );
                let text = format!(
                    "fn {caption}{before}{}\n{}",
                    action.statement(),
                    &body.text[byte..]
                );
                pending.insert(
                    batch.len(),
                    Case {
                        name: caption,
                        text: text.clone(),
                        row,
                        at,
                        action,
                        allowed,
                    },
                );
                batch.push_str(&text);
            }
        }
    }
    let mut errors = diagnostics(dir, &batch, &pending.keys().copied().collect());
    for (&start, c) in &pending {
        let codes = errors.remove(&start).unwrap_or_default();
        assert_eq!(
            codes.is_empty(),
            c.allowed,
            "{} page says {}, compiler says {codes:?}\n{}",
            c.name,
            c.allowed,
            c.text
        );
        assert!(
            codes.iter().all(|code| matches!(
                code.as_str(),
                "E0382" | "E0499" | "E0502" | "E0503" | "E0505" | "E0506"
            )),
            "{} unrelated error {codes:?}",
            c.name
        );
    }
    assert!(errors.is_empty());
    pending.into_values().collect()
}

// The page must also work on the changed programs rustc accepts.
// Count only this visit's events. A retained prefix is not a second use.
fn accepted(dir: &Path, group: &[&Case]) {
    let mut source = HELP.to_owned();
    let mut rows = vec![];
    for case in group {
        rows.push(line(&source) + case.row - 1);
        source.push_str(&case.text);
    }
    let checks = checked_pages(dir, &group[0].name, &source);
    assert_eq!(checks.len(), HELP.lines().count() + group.len());
    for (r, (case, row)) in checks
        .iter()
        .skip(HELP.lines().count())
        .zip(group.iter().zip(rows))
    {
        assert_eq!(r["name"], case.name);
        let mut seen = [false; 2];
        for v in visits(r) {
            let first = v["piece"]["first"].as_u64().unwrap() as usize;
            let count = v["events"].as_array().unwrap()[first..]
                .iter()
                .filter(|e| e["row"] == row && e["op"] == case.action.event())
                .count();
            assert!(count <= 1, "{} repeated event in one visit", case.name);
            let later = usize::from(v["piece"]["back"].as_bool().unwrap());
            seen[later] |= count > 0;
        }
        let live = !case.at.unreachable();
        assert_eq!(
            seen,
            [live, live && case.at != Before],
            "{} on L{row}",
            case.name
        );
    }
}

// Each context and each group has its own directory, its own compiler
// processes and no result another one reads. The order of the answers
// is the order of the questions, whichever finishes first.
fn side_by_side<T: Sync, R: Send>(jobs: &[T], ask: impl Fn(&Path, &T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let lanes = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    let mut answers: Vec<_> = std::thread::scope(|s| {
        let lanes: Vec<_> = (0..lanes)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = vec![];
                    while let Some((i, job)) = {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        jobs.get(i).map(|job| (i, job))
                    } {
                        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
                        mine.push((i, ask(dir.path(), job)));
                    }
                    mine
                })
            })
            .collect();
        lanes
            .into_iter()
            .flat_map(|lane| lane.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    answers.sort_by_key(|&(i, _)| i);
    assert_eq!(answers.len(), jobs.len());
    answers.into_iter().map(|(_, answer)| answer).collect()
}

#[test]
fn every_place_and_kind_of_use() {
    let mut contexts = vec![];
    for test in [true, false] {
        contexts.extend([(test, Free), (test, Refill)]);
        for until in [Leaving, Skipping, After, Test] {
            if until == Test && !test {
                continue;
            }
            for exclusive in [false, true] {
                contexts.push((test, Held { until, exclusive }));
            }
        }
    }
    let all: Vec<_> = side_by_side(&contexts, |dir, &(test, plan)| cases(dir, test, plan))
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(all.len(), 950);
    let positive: Vec<_> = all.iter().filter(|case| case.allowed).collect();
    assert_eq!(positive.len(), 532);
    assert_eq!(positive.iter().filter(|c| c.at.unreachable()).count(), 180);
    let groups: Vec<_> = positive.chunks(14).collect();
    side_by_side(&groups, |dir, group| accepted(dir, group));
}

#[test]
fn the_saved_address_still_needs_the_first_borrow() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let code = include_str!("../121/borrow_from_an_earlier_iteration.rs");
    let expected = BTreeMap::from([(0, ("keep_the_address".into(), Some("E0499")))]);
    check_batch(dir.path(), code, &expected);
}

#[test]
fn the_book_does_not_survive_the_iteration() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let mut code = String::from("fn read(book: &String) {}\nfn change(book: &mut String) {}\n");
    let mut answers = BTreeMap::new();
    let text = include_str!("../121/local_book.rs");
    for (name, row) in [
        ("close_on_continue", 6),
        ("replace_an_earlier_address", 18),
        ("leave_the_book", 38),
        ("two_ends", 44),
    ] {
        let start = text.find(&format!("fn {name}(")).unwrap();
        let end = text[start..].find("\n}\n").unwrap() + start + 3;
        let at = text
            .split_inclusive('\n')
            .take(row)
            .map(str::len)
            .sum::<usize>();
        assert!(start < at && at < end);
        answers.insert(code.len(), (name.to_owned(), Some("E0597")));
        code.push_str(&text[start..at]);
        code.push_str("    read(page);\n");
        code.push_str(&text[at..end]);
    }
    let name = "assign_to_a_parameter";
    answers.insert(code.len(), (name.to_owned(), Some("E0597")));
    writeln!(code, "fn {name}(mut page: &String, open: bool) {{").unwrap();
    code +=
        "    while open {\n        let book = String::new();\n        page = &book;\n    }\n}\n";
    check_batch(dir.path(), &code, &answers);
}
