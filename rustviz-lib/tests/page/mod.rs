//! The drawing's own tests: what a page draws, read as it is, against itself
//! (`drawing.rs`) and against rustc (`drawing_routes.rs`).
//!
//! A `Program` has three sources, all of one render (`RV3_CHECKS=1`):
//!
//! - the page, read by `read` element by element;
//! - the page's own list of marks (`list`): what each element stands for;
//! - rustc's record of the code (`rustc`), which knows nothing of the page.
//!
//! A rule is a name, a sentence and a function from a program to what is
//! wrong with it. `known.tsv` lists what is wrong today (`known`). Every rule
//! has a damage (`damage`): a way to break a good page that it must notice.
//!
//! A run checks every program there is. `DRAWING_ONLY=a,b` checks only those
//! whose name starts with one of these.
//! `DRAWING_FINDINGS=FILE` writes every finding as a row, known or not;
//! `DRAWING_PAGES=DIR` saves each program's page, code panel and records.
#![allow(dead_code)]

pub mod arrows;
pub mod damage;
pub mod events;
pub mod form;
pub mod known;
pub mod list;
pub mod read;
pub mod rustc;
pub mod shape;
pub mod texts;
pub mod values;
pub mod ways;

use super::common::{fixtures, workers};
use rustviz_lib::Rustviz;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, Once};
use std::{env, fs};

/// What a page says: its two panels, its list of marks, its warnings.
#[derive(Clone, PartialEq)]
pub struct Render { pub code: String, pub timeline: String, pub marks: Value, pub warnings: Vec<String> }

pub struct Program {
    pub name: String,
    pub source: Vec<String>,
    pub render: Render,
    pub page: read::Page,
    pub list: list::List,
    pub bodies: Rc<Vec<rustc::Body>>,
    positions: Rc<list::Positions>,
    followed: Rc<RefCell<BTreeMap<(u64, rustc::Place), Rc<rustc::Followed>>>>,
}

fn settings() {
    static SET: Once = Once::new();
    SET.call_once(|| {
        for (name, value) in [("RV_RUNNER", "local"), ("RV3_CHECKS", "1")] { env::set_var(name, value); }
        for name in ["RV3_FACTS", "RV3_CONTRACT", "RV3_RUSTC_EVENTS"] { env::remove_var(name); }
        super::common::use_render_cache();
    });
}

impl Program {
    pub fn of(name: &str) -> Result<Self, String> {
        settings();
        let source = fixtures::read_corpus(name);
        let mut rv = Rustviz::new(&source).map_err(|e| format!("{name}: {e}"))?;
        let mut checks = rv.take_checks().ok_or_else(|| format!("{name}: the plugin on PATH gives no `checks`: install this tree's"))?;
        if let Some(dir) = env::var_os("DRAWING_PAGES") {
            let base = std::path::Path::new(&dir).join(name);
            fs::create_dir_all(base.parent().unwrap()).unwrap();
            for (end, text) in [("code.svg", &rv.code_panel_string()), ("svg", &rv.timeline_panel_string()), ("json", &checks.to_string())] { fs::write(format!("{}.{end}", base.display()), text).unwrap(); }
        }
        let bodies = checks["rustc"].as_array().into_iter().flatten().map(|b| rustc::Body::read(b, &source)).collect();
        let render = Render { code: rv.code_panel_string(), timeline: rv.timeline_panel_string(), marks: checks["marks"].take(), warnings: rv.notes().to_vec() };
        let positions = list::Positions::read(&checks["witnesses"]);
        Self::read(name, source.lines().map(str::to_owned).collect(), render, Rc::new(bodies), Rc::new(positions), Rc::default())
    }
    /// The same program with another page.
    pub fn with(&self, render: Render) -> Result<Self, String> {
        Self::read(&self.name, self.source.clone(), render, self.bodies.clone(), self.positions.clone(), self.followed.clone())
    }

    fn read(name: &str, source: Vec<String>, render: Render, bodies: Rc<Vec<rustc::Body>>, positions: Rc<list::Positions>,
            followed: Rc<RefCell<BTreeMap<(u64, rustc::Place), Rc<rustc::Followed>>>>) -> Result<Self, String> {
        let mut page = read::Page::read(&render.timeline, &render.code).map_err(|e| format!("{name}: {e}"))?;
        let mut list = list::List::read(&render.marks, &positions).map_err(|e| format!("{name}: {e}"))?;
        for h in &page.headers { if let Some(c) = list.columns.get_mut(&h.said.hash) { c.is_reference = h.name.contains("|*"); } }
        // (The page numbers the rows it shows; the program can have hidden ones.)
        let row = |said: &mut read::Said| if let Some(r) = list.of.get(&said.id).and_then(|m| list.marks[*m].rows) { said.line = r.0 };
        page.dots.iter_mut().for_each(|d| row(&mut d.said));
        page.signs.iter_mut().for_each(|s| row(&mut s.said));
        Ok(Program { name: name.to_owned(), source, page, list, bodies, positions, followed, render })
    }
    pub fn body(&self, id: u64) -> Option<&rustc::Body> { self.bodies.iter().find(|b| b.id == id) }
    /// The columns that rustc's record says something of.
    pub fn columns(&self) -> impl Iterator<Item = (u64, &list::Column, &rustc::Body)> {
        self.list.columns.iter().filter(|(_, c)| !c.places.is_empty()).filter_map(|(h, c)| Some((*h, c, self.body(c.body?)?)))
    }
    pub fn follow(&self, body: &rustc::Body, place: &rustc::Place) -> Rc<rustc::Followed> {
        self.followed.borrow_mut().entry((body.id, place.clone())).or_insert_with(|| Rc::new(body.follow(place))).clone()
    }
    /// The lines of a column: the element, and the mark it draws.
    pub fn lines(&self, hash: u64) -> Vec<(&read::Stroke, &list::Mark)> {
        self.page.strokes.iter().filter(|s| s.said.hash == hash).filter_map(|s| Some((s, self.mark(&s.said.id)?))).collect()
    }
    /// The words of a source line, for a message.
    pub fn text(&self, line: usize) -> &str { line.checked_sub(1).and_then(|l| self.source.get(l)).map_or("", |s| s.trim()) }
    pub fn mark(&self, id: &str) -> Option<&list::Mark> { self.list.of.get(id).map(|&m| &self.list.marks[m]) }
}

/// One thing a rule found: the element it is about, and what is wrong.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Found { pub mark: String, pub message: String }

pub fn found(mark: impl Into<String>, message: impl Into<String>) -> Found { Found { mark: mark.into(), message: message.into() } }

pub struct Rule {
    pub name: &'static str,
    /// What is wrong where it finds something.
    pub says: &'static str,
    pub look: fn(&Program) -> Vec<Found>,
}

/// A finding of a rule in a program.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Row { pub rule: &'static str, pub program: String, pub mark: String, pub message: String }

pub fn check(program: &Program, rules: &[Rule]) -> Vec<Row> {
    let mut rows: Vec<Row> = rules.iter().flat_map(|r| (r.look)(program).into_iter()
        .map(|f| Row { rule: r.name, program: program.name.clone(), mark: f.mark, message: f.message })).collect();
    rows.sort();
    rows.dedup();
    rows
}

/// Runs `work` on each of `items`, as many at once as `common::workers` lets.
pub fn each<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    // One test after the other: a second one would start with the workers left
    // over, often a single one, and get no more when the first is done.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (next, out) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    workers::run(items.len(), || while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
        let r = work(item);
        out.lock().unwrap().push(r);
    });
    out.into_inner().unwrap()
}

/// The programs to check, and whether they are all there are.
pub fn programs() -> (Vec<String>, bool) {
    let mut names = fixtures::drawing_snippets();
    if let Ok(only) = env::var("DRAWING_ONLY") {
        names.retain(|n| only.split(',').any(|p| !p.is_empty() && n.starts_with(p)));
        return (names, false);
    }
    let whole = env::var_os("RV_INVARIANTS_ONLY").is_none();
    (names, whole)
}

/// The most memory this process has had, for whoever has to give it that much.
pub fn memory() {
    let peak = fs::read_to_string("/proc/self/status").ok().and_then(|s| Some(s.split("VmHWM:").nth(1)?.trim().split(' ').next()?.parse::<u64>().ok()? / 1024));
    if let Some(mb) = peak { eprintln!("at most {mb} MB of memory, {} workers", workers::limit()); }
}

/// What the plugin says of a program it won't draw, and the ones it says it of.
const REFUSAL: &str = "can't visualize this program yet";
const REFUSED: &[&str] = &["inline/corpus_let_chain_assigning_a_reference_variable_is_still_refused_1068", "inline/corpus_or_pattern_binding_from_different_places_refusals"];

/// Checks `rules` on every program against the list of known flaws.
pub fn hold(rules: &[Rule]) {
    let (names, whole) = programs();
    let results = each(&names, |name| std::panic::catch_unwind(|| Program::of(name).map(|p| check(&p, rules)))
        .unwrap_or_else(|_| Err(format!("{name}: a rule panicked"))));
    let (mut rows, mut failed) = (Vec::new(), Vec::new());
    for r in results { match r { Ok(r) => rows.extend(r), Err(e) => failed.push(e) } }
    memory();
    rows.sort();
    failed.sort();
    let refused: Vec<String> = failed.extract_if(.., |e| e.contains(REFUSAL)).map(|e| e.split(": ").next().unwrap().to_owned()).collect();
    if let Some(path) = env::var_os("DRAWING_FINDINGS") {
        let clean = |s: &str| s.replace(['\t', '\n'], " ");
        let text: String = rows.iter().map(|r| format!("{}\t{}\t{}\t{}\n", r.rule, r.program, clean(&r.mark), clean(&r.message))).collect();
        fs::write(path, format!("rule\tprogram\tmark\tmessage\n{text}")).unwrap();
    }
    assert!(failed.is_empty(), "programs that could not be checked: {failed:#?}");
    let expected: Vec<&str> = REFUSED.iter().copied().filter(|r| names.iter().any(|n| n == r)).collect();
    assert_eq!(refused, expected, "the programs the plugin says it can't draw yet");
    known::compare(rules, &names, whole, &rows);
}
