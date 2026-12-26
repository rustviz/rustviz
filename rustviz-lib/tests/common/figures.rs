//! Tables of facts about a program's figure, and the runner that checks them.
//!
//! `learner.rs` (short learner programs) and `regressions.rs` (programs an
//! earlier RustViz drew or explained wrongly) hold such tables. Each entry
//! states a few facts that rustc confirms (a use that compiles or is
//! rejected at that place), and what the figure says about them:
//!
//!   * `must_contain`: a mark whose tooltip must say this;
//!   * `lines`: what a column's line must show ([`Line`]);
//!   * `known_wrong`, `known_wrong_lines`: what the figure gets wrong today.
//!     The test fails once it is right, and asks for the entry to be moved;
//!   * `must_not_contain`: a false text a fix removed;
//!   * `crashes`: the plugin's error, for a program it can't draw today.
//!
//! The table states what is true, not what the plugin prints
//! (`rustviz-plugin/tests/learner/README.md`).
//!
//! A mark is named as in `marks::legacy`: `x@L4:dot`, `x@L4-6:line`,
//! `f>x@L4:arrow`, `x:name` (the name at the head of its line). Its Explain and its Brief text both count.
//!
//! The plugin runs with incremental compilation on, as `cargo` does for a
//! user: some crashes need it (a type with a lifetime in a query key).

use super::facts::Fact;
use super::geometry;
use super::marks::{self, Mark};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::{env, fs};

use rustviz_lib::Rustviz;

/// What a column's line shows. `a, b` are the rows between two source lines.
#[derive(Clone, Copy, Debug)]
pub enum Line {
    /// Not drawn as unusable on any row from `a` to `b`: rustc accepts a read.
    /// (A line can end where nothing needs the value any more.)
    Usable(&'static str, usize, usize),
    /// Not drawn as readable on any of them: rustc rejects a read.
    Unusable(&'static str, usize, usize),
    /// Only the named bypass from the branch to its join is readable.
    ReadableOnlyOnBypass(&'static str, usize, usize, usize),
    /// Both assignments skip the returning else, on different routes.
    SkipsReturningElse(&'static str, usize),
    /// Drawn as a filled bar on every one: the value can be changed there.
    Solid(&'static str, usize, usize),
    /// A dot with the drop mark on this line: a path that arrives or ends
    /// there drops the value, or what is left of it.
    Notch(&'static str, usize),
    /// No drop mark on this line: nothing is dropped there.
    NoNotch(&'static str, usize),
    /// The line runs on from the dot on `a` to the dot on `b`, without a gap.
    Leads(&'static str, usize, usize),
    /// A line runs from the lane beside `a` into another lane beside `b`: a
    /// guard, or one test of an `&&`, fails on `a`, and the path goes on
    /// there. Neither line needs a dot of the column.
    Forks(&'static str, usize, usize),
    /// No stop bar on this line: the value is still used later.
    NoStop(&'static str, usize),
    /// The column's dots on this line lie on no other column's line.
    Clear(&'static str, usize),
    /// The column's name isn't printed over another column's line.
    HeaderClear(&'static str),
    /// The dot on `b` stands in the same lane as the one on `a`.
    SameLane(&'static str, usize, usize),
    /// No dot of the column on this line stands off the column's own line.
    NoLooseDot(&'static str, usize),
    /// An arrow from the first column to the second on this line.
    Arrow(&'static str, &'static str, usize),
    /// The dot on `b` stands in another lane than the one on `a`.
    OtherLane(&'static str, usize, usize),
    /// A dot on this line has a text.
    Told(&'static str, usize),
    /// Drawn as two thin sides on every one, and usable: it can be read there
    /// but not changed (borrowed immutably, or not `mut`).
    ReadOnly(&'static str, usize, usize),
    /// Each of the column's dots on this line has a text, or stands on its
    /// column's line, or at the end of an arrow. (`NoLooseDot` is stricter: a
    /// text or an arrow doesn't excuse a dot off the line.)
    NoLoneDot(&'static str, usize),
}
pub use Line::*;

/// A finished page: its panels, and what its marks say as data.
pub struct Page { pub code: String, pub timeline: String, pub claims: serde_json::Value }

/// A mark, and a fact its text states (`says`) or must not state (`denies`).
pub type Stated = (&'static str, Fact);

/// A mark, and a text.
pub type Text = (&'static str, &'static str);

pub struct Program {
    pub id: &'static str,
    pub note: &'static str,
    pub says: &'static [Stated],
    pub denies: &'static [Stated],
    /// True, but the page doesn't say it yet, or says something else: the
    /// test fails once it does, and the entry moves to `says`.
    pub owed: &'static [Stated],
    pub must_contain: &'static [Text],
    pub must_not_contain: &'static [Text],
    /// The lead-in is true only together with the stated restriction.
    pub must_qualify: &'static [(&'static str, &'static str, &'static str)],
    pub absent_marks: &'static [&'static str],
    pub known_wrong: &'static [Text],
    pub lines: &'static [Line],
    pub known_wrong_lines: &'static [Line],
    /// A `data-rv-*` attribute that breaks rustviz-plugin/docs/element-ids.md today.
    pub known_wrong_attributes: &'static [&'static str],
    /// The start of a `data-rv-id`: a mark that should not be there at all.
    pub known_wrong_marks: &'static [&'static str],
    pub crashes: Option<&'static str>,
}

pub const PROGRAM: Program = Program {
    id: "",
    note: "",
    says: &[],
    denies: &[],
    owed: &[],
    must_contain: &[],
    must_not_contain: &[],
    must_qualify: &[],
    absent_marks: &[],
    known_wrong: &[],
    lines: &[],
    known_wrong_lines: &[],
    known_wrong_attributes: &[],
    known_wrong_marks: &[],
    crashes: None,
};

/// The page of a program, with what its marks say.
pub fn page(src: &str) -> Page {
    env::set_var("RV_RUNNER", "local");
    env::set_var("RV_CLAIMS", "1");
    super::use_render_cache();
    page_of(&Rustviz::new(src).unwrap_or_else(|e| panic!("{src}\n{e}")))
}

/// (Rendered with `RV_CLAIMS=1`.)
pub fn page_of(rv: &Rustviz) -> Page {
    Page { code: rv.code_panel_string(), timeline: rv.timeline_panel_string(), claims: rv.claims().cloned().unwrap_or_default() }
}

/// Whether a mark's text states the fact. (`mark`: as in the tables; empty:
/// any mark of the page.)
pub fn states(page: &Page, mark: &str, fact: &Fact) -> bool {
    if mark.is_empty() {
        let meta: std::collections::HashMap<String, (String, Option<String>)> = marks::marks(&page.timeline)
            .into_iter().map(|m| (m.id, (m.label, m.to_label))).collect();
        return page.claims.as_object().is_some_and(|all| all.iter().any(|(id, c)| {
            let (col, to_col) = match meta.get(id) {
                Some((l, t)) => (Some(l.as_str()), t.as_deref()),
                None => (None, None),
            };
            super::facts::holds_on(col, to_col, c, fact)
        }));
    }
    marks::legacy(&page.timeline, mark).unwrap_or_default().iter().any(|m| {
        page.claims.get(&m.id).is_some_and(|c| super::facts::holds_on(Some(&m.label), m.to_label.as_deref(), c, fact))
    })
}

/// `states`, or a failure with what is told there.
pub fn assert_says(page: &Page, says: &[Stated]) {
    for (mark, fact) in says {
        let told: Vec<String> = marks::legacy(&page.timeline, mark).unwrap_or_default().into_iter().map(|m| m.tip).collect();
        assert!(states(page, mark, fact), "{mark} must say {fact:?}, it says {told:?}");
    }
}

/// The programs of one test target.
pub struct Corpus {
    /// The environment variables' stem, as in `RV_LEARNER_ONLY`.
    pub name: &'static str,
    /// The programs' folder, from `rustviz-plugin/tests`.
    pub folder: &'static str,
    pub programs: Vec<&'static Program>,
}

impl Corpus {
    fn path(&self, id: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustviz-plugin/tests").join(self.folder).join(format!("{id}.rs"))
    }

    /// The ids of every program in the folder (not in its subfolders).
    pub fn files(&self) -> BTreeSet<String> {
        fs::read_dir(self.path("x").parent().unwrap()).expect("the programs' folder").map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "rs"))
            .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned()).collect()
    }

    pub fn ids(&self) -> BTreeSet<String> {
        self.programs.iter().map(|p| p.id.to_owned()).collect()
    }

    /// The panels, or the plugin's error.
    fn run(&self, id: &str) -> Result<Page, String> {
        let path = self.path(id);
        let src = fs::read_to_string(&path).map_err(|e| format!("read {path:?}: {e}"))?;
        let rv = Rustviz::new(&src).map_err(|e| e.to_string())?;
        Ok(page_of(&rv))
    }

    /// What is wrong with the table itself: an entry listed twice, without
    /// a file or a check, with a malformed mark, or with an unexplained
    /// `known_wrong`.
    pub fn table_problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut ids = BTreeSet::new();
        for p in &self.programs {
            if !ids.insert(p.id.to_owned()) {
                problems.push(format!("{} is listed twice", p.id));
            }
            let texts = p.must_contain.len() + p.must_not_contain.len() + p.known_wrong.len();
            let checks = p.says.len() + p.denies.len() + p.owed.len() + texts + p.lines.len() + p.known_wrong_lines.len() + p.known_wrong_marks.len()
                + p.must_qualify.len() + p.absent_marks.len();
            if (checks == 0) != p.crashes.is_some() {
                problems.push(format!("{}: state what the figure must show, or its crash, not both", p.id));
            }
            let named = p.must_contain.iter().chain(p.must_not_contain).chain(p.known_wrong).map(|t| t.0);
            for mark in named.chain(p.must_qualify.iter().map(|t| t.0)).chain(p.says.iter().chain(p.denies).chain(p.owed).map(|t| t.0)) {
                if !mark.is_empty() && marks::legacy("<svg/>", mark).is_none() {
                    problems.push(format!("{}: `{mark}` is not a mark", p.id));
                }
            }
            if p.note.is_empty() && !(p.known_wrong.is_empty() && p.known_wrong_lines.is_empty() && p.known_wrong_marks.is_empty()) {
                problems.push(format!("{}: say in `note` why the known-wrong part is wrong", p.id));
            }
        }
        problems.extend(ids.iter().filter(|id| !self.path(id).is_file()).map(|f| format!("{f} has no file")));
        problems
    }

    /// Write the marks and the panel of any programs in the folder, in a
    /// table or not: `RV_<NAME>_PROGRAMS=a,b` into `RV_<NAME>_DUMP`.
    pub fn dump_figures(&self) {
        ensure_plugin_installed();
        let ids = self.setting("PROGRAMS").expect("which programs");
        let dir = self.setting("DUMP").expect("where to write");
        self.prepare(&dir);
        let ids: Vec<&str> = ids.split(',').filter(|p| !p.is_empty()).collect();
        let next = AtomicUsize::new(0);
        super::workers::run(ids.len(), || loop {
            let Some(id) = ids.get(next.fetch_add(1, Ordering::SeqCst)) else { break };
            dump(&dir, id, &self.run(id));
        });
    }

    /// Read `RV_<NAME>_<key>`, and unset it: a variable called RV* is part
    /// of the render cache's key.
    fn setting(&self, key: &str) -> Option<String> {
        let key = format!("RV_{}_{key}", self.name);
        let value = env::var(&key).ok();
        env::remove_var(&key);
        value
    }

    /// Before the first render.
    fn prepare(&self, dump_dir: &str) {
        if !dump_dir.is_empty() {
            fs::create_dir_all(dump_dir).expect("create the dump folder");
        }
        env::set_var("RV_RUNNER", "local");
        env::set_var("RV_CLAIMS", "1");
        env::set_var("CARGO_INCREMENTAL", "1");
        super::use_render_cache();
    }

    /// Render every program, or those `RV_<NAME>_ONLY` picks, and check its entry.
    pub fn check_figures(&self) {
        ensure_plugin_installed();
        let only = self.setting("ONLY").unwrap_or_default();
        let dump_dir = self.setting("DUMP");
        self.prepare(dump_dir.as_deref().unwrap_or_default());

        let prefixes: Vec<&str> = only.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
        let selected: Vec<&Program> = self.programs.iter().copied()
            .filter(|p| prefixes.is_empty() || prefixes.iter().any(|x| p.id.starts_with(x))).collect();
        assert!(!selected.is_empty(), "RV_{}_ONLY={only} selects no program", self.name);

        let next = AtomicUsize::new(0);
        let failures = Mutex::new(Vec::new());
        super::workers::run(selected.len(), || loop {
            let Some(p) = selected.get(next.fetch_add(1, Ordering::SeqCst)) else { break };
            let outcome = self.run(p.id);
            if let Some(dir) = &dump_dir {
                dump(dir, p.id, &outcome);
            }
            let mut found = Vec::new();
            check(p, &outcome, &mut found);
            failures.lock().unwrap().extend(found);
        });
        let mut failures = failures.into_inner().unwrap();
        failures.sort();
        assert!(failures.is_empty(), "{} failure(s) in {} programs:\n  {}\n(RV_{}_DUMP=<dir> writes what the \
            plugin drew)", failures.len(), selected.len(), failures.join("\n  "), self.name);
    }
}

fn ensure_plugin_installed() {
    let ok = Command::new("cargo").args(["rv-plugin", "--help"])
        .stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    assert!(ok, "`cargo rv-plugin` not on PATH. Run `cargo install --path rustviz-plugin --locked` \
        (or `./setup.sh`) before `cargo test`.");
}


/// Tooltips use ’; the table is written with '.
fn straight(s: &str) -> String {
    s.replace('’', "'")
}

fn says(m: &Mark, text: &str) -> bool {
    straight(&m.tip).contains(text)
}

/// Whether a timeline panel shows `line`: for the facts' own controls.
pub fn panel_shows(line: Line, svg: &str) -> bool {
    let doc = roxmltree::Document::parse(svg).expect("timeline svg parses");
    shows(line, &marks::marks(svg), &geometry::parse(&doc))
}

/// Whether the figure shows `line`.
fn shows(line: Line, marks: &[Mark], geo: &geometry::Geo) -> bool {
    // A column's strokes between a row and the next. A grey stroke only
    // passes the rows of an arm that isn't taken.
    let strokes = |var: &str, row: usize| -> Vec<&Mark> {
        marks.iter().filter(|m| matches!(m.kind.as_str(), "line" | "branch_line") && m.label == var
            && m.line <= row && row < m.line_end
            && m.state.as_deref().is_some_and(|s| !s.ends_with("_gray"))).collect()
    };
    // Where only its lines beside the other arm's code are, which are pale, those.
    let with_pale = |var: &str, row: usize| -> Vec<&Mark> {
        let own = strokes(var, row);
        if !own.is_empty() { return own; }
        marks.iter().filter(|m| matches!(m.kind.as_str(), "line" | "branch_line") && m.label == var && m.line <= row && row < m.line_end).collect()
    };
    let state = |m: &Mark, state: &str| m.state.as_deref() == Some(state);
    let readable = |m: &Mark, row: usize| {
        (state(m, "full_privilege") || state(m, "partial_privilege")) && !m.dashed_at(row)
    };
    // A dot's place. (A few dots are drawn without a circle.)
    let spot = |d: &Mark| d.spot.unwrap_or((d.xs.0, d.ys.0));
    let on = |kind: &str, var: &str, line: usize| -> Vec<&Mark> {
        marks.iter().filter(|m| m.kind == kind && m.label == var && m.line == line).collect()
    };
    match line {
        // (Where nothing needs the value any more its line can end; beside it
        // can run the lane of a path that skips these rows.)
        Usable(var, a, b) => (a..b).all(|row| { let s = strokes(var, row); s.is_empty() || s.iter().any(|m| readable(m, row)) })
            && marks.iter().any(|m| m.label == var),
        Unusable(var, a, b) => {
            // When a variable is captured by a closure, the outer column and the
            // closure's inner column share `m.label` but have distinct `m.var` identities.
            // Check the outer column (the one declared earliest) so an inner capture
            // being readable inside the closure body doesn't mask an unusable outer binding.
            let active_vars: BTreeSet<&str> = (a..b)
                .flat_map(|row| strokes(var, row))
                .map(|m| m.var.as_str())
                .collect();
            let target = active_vars.into_iter().min_by_key(|&vid| {
                marks.iter()
                    .filter(|m| m.var == vid && matches!(m.kind.as_str(), "line" | "branch_line" | "dot"))
                    .map(|m| m.line)
                    .min()
                    .unwrap_or(usize::MAX)
            });
            !(a..b).any(|row| {
                strokes(var, row)
                    .into_iter()
                    .filter(|m| target.is_none_or(|t| m.var == t))
                    .any(|m| readable(m, row))
            })
        }
        ReadableOnlyOnBypass(var, start, a, b) => start < a && a < b && (a..b).all(|row| {
            let s = strokes(var, row);
            !s.is_empty() && s.iter().all(|m| m.kind == "branch_line" && m.other_arm
                && m.line == start && m.line_end == b && readable(m, row))
        }),
        SkipsReturningElse(var, row) => {
            let outer = "This path skips the else if test and its branches.";
            let inner = "This path skips the else branch.";
            let s = marks.iter().filter(|m| matches!(m.kind.as_str(), "line" | "branch_line")
                && m.label == var && m.line <= row && row < m.line_end).collect::<Vec<_>>();
            s.iter().all(|m| m.kind == "branch_line" && state(m, "full_privilege_gray")
                && (m.tip == outer || m.tip == inner))
                && [outer, inner].iter().all(|&text| s.iter().any(|m| m.tip == text))
        }
        // (Its lines beside the other arm's code are pale, and are lines all the same.)
        Solid(var, a, b) => (a..b).all(|row| {
            let s = with_pale(var, row);
            !s.is_empty() && !s.iter().any(|m| m.hollow)
        }),
        Notch(var, line) => on("dot", var, line).iter().any(|m| m.notch || m.drop),
        NoNotch(var, line) => {
            // (No dot at all: the line ended before, nothing is dropped. Hollow: on some of the ways only.)
            !on("dot", var, line).iter().any(|m| m.drop)
        }
        Leads(var, a, b) => geo.path_leads(var, &a.to_string(), &b.to_string()),
        Forks(var, a, b) => geo.path_changes_lane(var, &a.to_string(), &b.to_string()),
        NoStop(var, line) => on("stop_bar", var, line).is_empty(),
        Clear(var, line) => {
            let dots = on("dot", var, line);
            !dots.is_empty() && !dots.iter().map(|d| spot(d)).any(|(x, y)| marks.iter().any(|s| matches!(s.kind.as_str(), "line" | "branch_line")
                && s.label != var && s.xs.1 - s.xs.0 < 5.0 && s.xs.0 - 1.0 <= x && x <= s.xs.1 + 1.0
                && s.ys.0 <= y && y <= s.ys.1))
        }
        HeaderClear(var) => {
            let mut headers = marks.iter().filter(|m| m.kind == "header" && m.label == var).filter_map(|m| m.header).peekable();
            // Half a letter is about 3.6 px wide, and a letter 9 px high.
            headers.peek().is_some() && !headers.any(|(x, y, letters)| marks.iter().any(|s| {
                let half = 3.6 * letters as f64;
                matches!(s.kind.as_str(), "line" | "branch_line") && s.label != var
                    && s.xs.0 < x + half && x - half < s.xs.1 && s.ys.0 < y - 1.0 && y - 9.0 < s.ys.1
            }))
        }
        SameLane(var, a, b) => {
            let (a, b) = (on("dot", var, a), on("dot", var, b));
            !b.is_empty() && b.iter().all(|b| a.iter().any(|a| (spot(a).0 - spot(b).0).abs() < 1.0))
        }
        NoLooseDot(var, line) => on("dot", var, line).iter().all(|d| {
            let (x, y) = spot(d);
            marks.iter().any(|s| matches!(s.kind.as_str(), "line" | "branch_line") && s.var == d.var
                && s.xs.0 - 1.0 <= x && x <= s.xs.1 + 1.0 && s.ys.0 - 1.0 <= y && y <= s.ys.1 + 1.0)
        }),
        Arrow(from, to, line) => on("arrow", from, line).iter().any(|m| m.to_label.as_deref() == Some(to)),
        OtherLane(var, a, b) => {
            let (a, b) = (on("dot", var, a), on("dot", var, b));
            !a.is_empty() && !b.is_empty() && !b.iter().any(|b| a.iter().any(|a| (spot(a).0 - spot(b).0).abs() < 1.0))
        }
        Told(var, line) => on("dot", var, line).iter().any(|m| !m.tip.is_empty()),
        ReadOnly(var, a, b) => (a..b).all(|row| {
            let s = with_pale(var, row);
            !s.is_empty() && s.iter().all(|m| m.hollow && (m.state.as_deref().is_some_and(|s| s.ends_with("_gray")) || readable(m, row)))
        }),
        NoLoneDot(var, line) => {
            let near = |(a, b): (f64, f64), at: f64| a - 6.0 <= at && at <= b + 6.0;
            on("dot", var, line).iter().all(|d| !d.tip.is_empty()
                || marks.iter().any(|m| matches!(m.kind.as_str(), "line" | "branch_line") && m.var == d.var
                    && near(m.xs, spot(d).0) && near(m.ys, spot(d).1))
                || marks.iter().any(|m| m.kind == "arrow" && m.line == d.line
                    && (m.var == d.var || m.to.as_ref() == Some(&d.var))))
        }
    }
}

/// `<dir>/<id>.txt`, `.svg` (the timeline) and `.code.svg`; `/` in the id is `__`.
fn dump(dir: &str, id: &str, outcome: &Result<Page, String>) {
    let id = id.replace('/', "__");
    let mut out = String::new();
    match outcome {
        Err(e) => out.push_str(e),
        Ok(Page { code, timeline, .. }) => {
            for m in marks::marks(timeline) {
                let to = m.to_label.as_ref().map(|t| format!(">{t}")).unwrap_or_default();
                let end = if m.line_end != m.line { format!("-{}", m.line_end) } else { String::new() };
                let dashed: String = (m.line..m.line_end).filter(|&r| m.dashed_at(r)).map(|r| format!(" dashed-L{r}")).collect();
                let _ = writeln!(out, "{}{to}@L{}{end}:{} [{}{}{dashed}] {}", m.label, m.line, m.kind,
                    m.state.as_deref().unwrap_or(""), if m.notch { "notch" } else { "" }, m.tip);
            }
            let _ = fs::write(Path::new(dir).join(format!("{id}.svg")), timeline);
            let _ = fs::write(Path::new(dir).join(format!("{id}.code.svg")), code);
        }
    }
    let _ = fs::create_dir_all(dir);
    fs::write(Path::new(dir).join(format!("{id}.txt")), out).expect("write dump");
}

fn check(p: &Program, outcome: &Result<Page, String>, failures: &mut Vec<String>) {
    let mut fail = |what: String| failures.push(format!("{}: {what}", p.id));
    let page @ Page { code, timeline, .. } = match (outcome, p.crashes) {
        (Err(e), Some(known)) if e.contains(known) => return,
        (Err(e), _) => return fail(format!("does not render: {}", e.chars().take(600).collect::<String>())),
        (Ok(_), Some(_)) => return fail("renders now. Drop `crashes`, and state what its figure must show.".into()),
        (Ok(panels), None) => panels,
    };
    for (panel, svg) in [("code", code), ("timeline", timeline)] {
        if let Some(e) = super::svg::xml_error(svg) {
            return fail(format!("the {panel} panel is not well-formed XML: {e}"));
        }
        let mut problems = super::svg::rv_problems(svg);
        if panel == "timeline" {
            for known in p.known_wrong_attributes {
                let before = problems.len();
                problems.retain(|p| !p.contains(known));
                if problems.len() == before {
                    fail(format!("{known:?} is no longer wrong. Drop it from known_wrong_attributes."));
                }
            }
        }
        if !problems.is_empty() {
            fail(format!("the {panel} panel's data-rv-* attributes: {problems:?}"));
        }
    }
    for known in p.known_wrong_marks.iter().filter(|m| !timeline.contains(&format!("data-rv-id=\"{m}"))) {
        fail(format!("{known:?} is no longer drawn. Drop it from known_wrong_marks."));
    }
    let marks = marks::marks(timeline);
    for prefix in p.absent_marks {
        if marks.iter().any(|m| m.id.starts_with(prefix)) || timeline.contains(&format!("data-rv-id=\"{prefix}")) {
            fail(format!("mark starting with {prefix:?} reappeared"));
        }
    }
    let geo = geometry::parse(&roxmltree::Document::parse(timeline).expect("checked above"));
    let at = |mark: &str| marks::legacy(timeline, mark).unwrap_or_default();
    let shown = |(mark, text): &Text| at(mark).iter().any(|m| says(m, text));

    for &(mark, lead, restriction) in p.must_qualify {
        let mut found = false;
        for m in at(mark) {
            for s in [straight(&m.tip)] {
                if s.contains(lead) {
                    found = true;
                    if !s.contains(restriction) {
                        fail(format!("{mark} says {lead:?} without {restriction:?} in {s:?}"));
                    }
                }
            }
        }
        if !found {
            fail(format!("{mark} lost the qualified statement {lead:?}"));
        }
    }

    let states = |(mark, fact): &Stated| states(page, mark, fact);
    let tips = |mark: &str| at(mark).into_iter().map(|m| m.tip).collect::<Vec<_>>();
    for t in p.says.iter().filter(|t| !states(t)) {
        fail(format!("{} must say {:?}, it says {:?}", t.0, t.1, tips(t.0)));
    }
    for t in p.denies.iter().filter(|t| states(t)) {
        fail(format!("{} says {:?}, which is false: {:?}", t.0, t.1, tips(t.0)));
    }
    for t in p.owed.iter().filter(|t| states(t)) {
        fail(format!("{} says {:?} now. Move it from owed to says.", t.0, t.1));
    }
    for t in p.must_contain.iter().filter(|t| !shown(t)) {
        let tips: Vec<_> = at(t.0).into_iter().map(|m| m.tip).collect();
        fail(format!("{} must say {:?}, it says {tips:?}", t.0, t.1));
    }
    for t in p.must_not_contain.iter().filter(|t| shown(t)) {
        fail(format!("{} says {:?} again, which is false", t.0, t.1));
    }
    for t in p.known_wrong.iter().filter(|t| !shown(t)) {
        let tips: Vec<_> = at(t.0).into_iter().map(|m| m.tip).collect();
        fail(format!("{} no longer says {:?}. If a fix removed it, move it to must_not_contain and put the \
            correct text in must_contain. Now: {tips:?}", t.0, t.1));
    }
    for &l in p.lines.iter().filter(|&&l| !shows(l, &marks, &geo)) {
        fail(format!("the figure must show {l:?}"));
    }
    for &l in p.known_wrong_lines.iter().filter(|&&l| shows(l, &marks, &geo)) {
        fail(format!("the figure shows {l:?} now. Move it from known_wrong_lines to lines."));
    }
}
