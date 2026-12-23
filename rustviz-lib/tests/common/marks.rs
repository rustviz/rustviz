//! Picking timeline marks by what they stand for, the same way under both
//! renderers.
//!
//! A mark is named by its place (`data-rv-var`), the source line(s) it is
//! on (`data-rv-line`, `data-rv-line-end`) and its kind (`data-rv-kind`):
//! both renderers write these, with the same values, for the same program.
//! A test must not pick a mark by its `data-rv-id`: the id spells out the
//! renderer's own event names, segment splits and `#n` numbering, which
//! differ between the default renderer and the single-source one
//! and are opaque by contract
//! (`rustviz-plugin/docs/element-ids.md`, "Ids").
//!
//! Where one line of a place has several marks of one kind, a test narrows
//! by the effect the mark states ([`Role`]). Under the single-source
//! renderer that is read off the compiler identity `data-rv-effect` (the
//! MIR effect's role, e.g. `BorrowEnd@bb4[2]~bb6[0]/loan0`); the default
//! renderer writes no compiler identity, so there it is read off the
//! documented event groups of `data-rv-event` (element-ids.md, "For coarse
//! analysis"). A role is never inferred from tooltip text.

/// What kind of mark (`data-rv-kind`). `Stroke` is any stretch of a
/// column (`line` or `branch_line`): whether a stretch is drawn as the
/// trunk or as an arm is layout, which the two renderers decide
/// differently. `Arm` and `Trunk` are for a test about that layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dot,
    Stroke,
    Arm,
    Trunk,
    Bracket,
    Arrow,
    Call,
    Fn,
    Note,
    StopBar,
}

impl Kind {
    fn admits(self, kind: &str) -> bool {
        match self {
            Kind::Dot => kind == "dot",
            Kind::Stroke => kind == "line" || kind == "branch_line",
            Kind::Arm => kind == "branch_line",
            Kind::Trunk => kind == "line",
            Kind::Bracket => kind == "bracket",
            Kind::Arrow => kind == "arrow",
            Kind::Call => kind == "call",
            Kind::Fn => kind == "fn",
            Kind::Note => kind == "note",
            Kind::StopBar => kind == "stop_bar",
        }
    }

    /// Marks that span rows (selected by the interval they cover).
    fn spans(self) -> bool {
        matches!(self, Kind::Stroke | Kind::Arm | Kind::Trunk | Kind::Bracket)
    }
}

/// The role of an effect a mark states. Under the single-source renderer
/// these are the fact layer's effect roles (`data-rv-effect`'s
/// `{role}@…`), plus the control-flow marks every renderer names the same
/// way (`branch`, `branch_join`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The place gets a value (a store, a call's result, a copy into it).
    Init,
    Move,
    /// The place's value is copied out.
    Copy,
    /// A loan of the place is issued, or the place takes one.
    Borrow,
    /// A loan ends (borrowck's end of the region).
    BorrowEnd,
    /// A holder's last use of a loan that continues (D14). The default
    /// renderer draws it as the reference's `*_die`.
    HoldEnd,
    /// The place's value is dropped (at a scope end, a reassignment, an
    /// exit, an unwind).
    Drop,
    /// The place's scope ends, whether or not anything is dropped.
    ScopeEnd,
    /// A temporary is dropped.
    TempDrop,
    /// The split of a conditional (`branch`).
    Fork,
    /// Its join (`branch_join`).
    Join,
}

impl Role {
    /// The `data-rv-effect` roles (single-source renderer) that state it.
    fn effect_roles(self) -> &'static [&'static str] {
        match self {
            Role::Init => &["Init"],
            Role::Move => &["Move"],
            Role::Copy => &["Copy"],
            Role::Borrow => &["Borrow"],
            Role::BorrowEnd => &["BorrowEnd"],
            Role::HoldEnd => &["HoldEnd"],
            Role::Drop => &["Drop"],
            Role::ScopeEnd => &["ScopeEnd", "StorageDead", "Drop"],
            Role::TempDrop => &["TempDrop"],
            Role::Fork | Role::Join => &[],
        }
    }

    /// `data-rv-origin`s that state it without an effect of their own (a
    /// function's exit has no MIR statement for its locals' scope end).
    fn origins(self) -> &'static [&'static str] {
        match self {
            Role::ScopeEnd => &["fn_exit", "scope_end_without_effect", "scope_end_exit_ambiguous"],
            _ => &[],
        }
    }

    /// The default renderer's events in the documented group of the role
    /// (element-ids.md): it writes no compiler identity.
    fn events(self) -> &'static [&'static str] {
        match self {
            Role::Init => &["acquire", "copy", "static_borrow", "mutable_borrow", "owner_drop_at_reassign"],
            Role::Move => &["move", "closure_call", "or_alt_move", "loop_exit_move"],
            Role::Copy => &["duplicate", "copy"],
            Role::Borrow => &["static_lend", "mutable_lend", "static_borrow", "mutable_borrow",
                "pass_by_static_reference", "pass_by_mutable_reference", "or_alt_lend", "or_alt_borrow"],
            Role::BorrowEnd => &["static_reacquire", "mutable_reacquire", "static_die", "mutable_die", "ref_die"],
            Role::HoldEnd => &["static_die", "mutable_die", "ref_die"],
            Role::Drop => &["owner_drop_at_reassign", "owner_drop_if_try_returns", "owner_drop_unless_returned",
                "manually_drop_by_hand", "loop_iterator_drop", "tuple_temp_drop"],
            Role::ScopeEnd => &["owner_go_out_of_scope", "ref_go_out_of_scope"],
            Role::TempDrop => &["temporary_drop"],
            Role::Fork => &["branch"],
            Role::Join => &["branch_join"],
        }
    }
}

/// One drawn mark (a node with `data-rv-id` and no `data-rv-part`).
#[derive(Clone, Debug)]
pub struct Mark {
    /// Only for messages: never select by it.
    pub id: String,
    pub kind: String,
    pub var: String,
    /// Source spelling, for selectors written as Rust source names. `var`
    /// remains the distinct column identity even when labels are equal.
    pub label: String,
    /// An arrow's or `fn` logo's destination column.
    pub to: Option<String>,
    pub to_label: Option<String>,
    pub line: usize,
    /// The last line a stroke or bracket covers (`line` for a dot).
    pub line_end: usize,
    pub events: Vec<String>,
    pub effects: Vec<String>,
    pub origins: Vec<String>,
    pub state: Option<String>,
    /// The stroke jumps over the other arm of a decision.
    pub other_arm: bool,
    /// The attribute `data-rv-drop`.
    pub drop: bool,
    /// The notch is painted. Under V2 it can differ from `drop`: a drop that
    /// only some arriving paths make has the attribute without the notch.
    pub notch: bool,
    /// Whether the figure carries compiler identities (the single-source
    /// renderer writes `data-rv-site` on every mark it paints).
    pub compiler_ids: bool,
    /// The tooltip as the page shows it: markup removed, entities decoded,
    /// one string (a shared dot's `• …` bullets run together).
    pub tip: String,
    /// The tooltip split at `<br>`, each line plain (as `tooltip_lines`).
    pub lines: Vec<String>,
    /// The Brief tooltip (`data-tooltip-brief`), plain; empty when none.
    pub brief: String,
    /// A stroke drawn as two thin sides, not as a filled bar.
    pub hollow: bool,
    /// A header's text: its middle, its baseline and its number of letters
    /// (`size|*size` for a reference).
    pub header: Option<(f64, f64, usize)>,
    /// A stroke's dash pattern (`stroke-dasharray`): empty when solid.
    pub dash: Vec<f64>,
    /// The x and y ranges of what it draws (circles' centres, line and
    /// polyline points).
    pub xs: (f64, f64),
    pub ys: (f64, f64),
    /// Where a dot stands: its circle's centre. (`xs` and `ys` take in the
    /// notch, a triangle around that centre.)
    pub spot: Option<(f64, f64)>,
}

fn plain(t: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in t.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

impl Mark {
    /// Whether the mark states an effect of `role`.
    pub fn states(&self, role: Role) -> bool {
        let control = match role {
            Role::Fork => Some("branch"),
            Role::Join => Some("branch_join"),
            _ => None,
        };
        if let Some(ev) = control {
            // The control-flow marks have no MIR effect; both renderers
            // name them by the same event.
            return self.events.iter().any(|e| e == ev);
        }
        if self.compiler_ids {
            // The single-source renderer: its compiler identities.
            let roles = role.effect_roles();
            self.effects.iter().any(|e| roles.contains(&e.split('@').next().unwrap_or("")))
                || self.origins.iter().any(|o| role.origins().contains(&o.as_str()))
        } else {
            let events = role.events();
            self.events.iter().any(|e| events.contains(&e.as_str()))
                || (role == Role::Drop && self.drop)
        }
    }

    /// Whether a vertical stroke is dashed between `row` and the next. One
    /// that turns dashed part of the way (a holder past the move of what it
    /// borrows) starts with one long dash.
    pub fn dashed_at(&self, row: usize) -> bool {
        if self.dash.is_empty() || row < self.line || row >= self.line_end {
            return false;
        }
        let rows = (self.line_end - self.line) as f64;
        let at = (self.ys.1 - self.ys.0) * ((row - self.line) as f64 + 0.5) / rows;
        let mut end = 0.0;
        // The run (on or off) that reaches this far down.
        let run = self.dash.iter().cycle().take(10_000).find(|&&d| { end += d; end >= at });
        run.is_none_or(|&d| d <= 8.0)
    }

    /// The centre of what it draws.
    pub fn centre(&self) -> (f64, f64) {
        ((self.xs.0 + self.xs.1) / 2.0, (self.ys.0 + self.ys.1) / 2.0)
    }
}

/// The lines one sees of a mark. A `branch_line` is named on an invisible
/// hover polygon: its paint is in its parts (`<id>/line`, `/side1`, `/side2`)
/// or, once it was repainted, in lines without an id right after it.
fn painted<'a, 'i>(n: roxmltree::Node<'a, 'i>, by_id: &std::collections::HashMap<&str, roxmltree::Node<'a, 'i>>) -> Vec<roxmltree::Node<'a, 'i>> {
    let seen = |d: &roxmltree::Node| (d.has_tag_name("line") || d.has_tag_name("polyline")) && !d.attribute("style").is_some_and(|s| s.replace(' ', "").contains("stroke:transparent"));
    let mut out: Vec<_> = n.descendants().filter(seen).collect();
    if n.has_tag_name("polygon") {
        let id = n.attribute("data-rv-id").unwrap_or("");
        out.extend(["line", "side1", "side2"].iter().filter_map(|part| by_id.get(format!("{id}/{part}").as_str()))
            .flat_map(|part| part.descendants()).filter(seen));
        out.extend(n.next_siblings().skip(1).filter(|d| d.is_element())
            .take_while(|d| d.has_tag_name("line") && d.attribute("data-rv-id").is_none() && d.attribute("data-hash") == n.attribute("data-hash"))
            .filter(seen));
    }
    out
}

/// Every mark of a timeline panel, in document order.
pub fn marks(svg: &str) -> Vec<Mark> {
    let doc = roxmltree::Document::parse(svg).expect("timeline svg parses");
    let by_id = doc.descendants().filter_map(|n| Some((n.attribute("data-rv-id")?, n))).collect();
    let compiler_ids = doc.descendants().any(|n| n.attribute("data-rv-site").is_some() || n.attribute("data-rv-effect").is_some());
    let is_hollow = |n: roxmltree::Node| n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == "hollow"));
    // A lane's two sides are parts of their own (`<id>/side1`), next to the mark.
    let hollow_sides: std::collections::HashSet<&str> = doc.descendants()
        .filter(|n| n.attribute("data-rv-part").is_some() && is_hollow(*n))
        .filter_map(|n| n.attribute("data-rv-id")?.rsplit_once('/').map(|(id, _)| id)).collect();
    let mut out = Vec::new();
    for n in doc.descendants().filter(|n| n.attribute("data-rv-id").is_some() && n.attribute("data-rv-part").is_none()) {
        let a = |k: &str| n.attribute(k).unwrap_or("");
        let list = |k: &str| a(k).split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let line = a("data-rv-line").parse().unwrap_or(0);
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        for d in n.descendants() {
            let num = |k: &str| d.attribute(k).and_then(|a| a.parse::<f64>().ok());
            xs.extend(["x1", "x2", "cx"].into_iter().filter_map(num));
            ys.extend(["y1", "y2", "cy"].into_iter().filter_map(num));
            if let Some(p) = d.attribute("points") {
                let nums: Vec<f64> = p.split([' ', ',']).filter_map(|w| w.parse().ok()).collect();
                xs.extend(nums.iter().step_by(2));
                ys.extend(nums.iter().skip(1).step_by(2));
            }
        }
        let range = |v: &[f64]| (v.iter().copied().fold(f64::INFINITY, f64::min), v.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let raw = a("data-tooltip-text");
        let paint = painted(n, &by_id);
        out.push(Mark {
            id: a("data-rv-id").to_owned(),
            kind: a("data-rv-kind").to_owned(),
            var: a("data-rv-var").to_owned(),
            label: n.attribute("data-rv-label").unwrap_or_else(|| a("data-rv-var")).to_owned(),
            to: n.attribute("data-rv-to").map(str::to_owned),
            to_label: n.attribute("data-rv-to-label").or_else(|| n.attribute("data-rv-to")).map(str::to_owned),
            line,
            line_end: a("data-rv-line-end").parse().unwrap_or(line),
            events: list("data-rv-event"),
            effects: list("data-rv-effect"),
            origins: list("data-rv-origin"),
            state: n.attribute("data-rv-state").map(str::to_owned),
            other_arm: a("data-rv-rule") == "other_arm" && a("data-rv-jump") == "true",
            drop: a("data-rv-drop") == "true",
            notch: n.descendants().any(|d| d.attribute("style").is_some_and(|s| s.contains("--rv-drop-notch"))),
            compiler_ids,
            tip: plain(&super::contract::expand_lead_in(raw)),
            lines: raw.split("<br>").map(plain).collect(),
            brief: plain(a("data-tooltip-brief")),
            dash: paint.iter().find_map(|d| d.attribute("style")?.split("stroke-dasharray:").nth(1)).map(|d| {
                d.split(';').next().unwrap_or("").split_whitespace().filter_map(|w| w.parse().ok()).collect()
            }).unwrap_or_default(),
            hollow: paint.iter().any(|d| is_hollow(*d)) || hollow_sides.contains(a("data-rv-id")),
            header: a("x").parse().ok().zip(a("y").parse().ok()).filter(|_| a("data-rv-kind") == "header").map(|(x, y)| {
                (x, y, n.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).flat_map(|t| t.trim().chars()).count())
            }),
            xs: range(&xs),
            ys: range(&ys),
            spot: n.descendants().find(|d| d.has_tag_name("circle") && a("data-rv-kind") == "dot")
                .and_then(|c| Some((c.attribute("cx")?.parse().ok()?, c.attribute("cy")?.parse().ok()?))),
        });
    }
    out
}

/// A selection: the marks of one place on one line (or, for strokes and
/// brackets, the ones covering an interval), of one kind.
#[derive(Clone, Debug)]
pub struct Sel {
    place: String,
    from: usize,
    to: usize,
    kind: Kind,
    target: Option<String>,
    roles: Vec<Role>,
    state: Option<String>,
}

/// The marks of `place` on source line `line` of `kind`. For a stroke or
/// bracket: those covering line `line` (use [`stroke`] for an interval).
pub fn mark(place: &str, line: usize, kind: Kind) -> Sel {
    Sel { place: place.to_owned(), from: line, to: line, kind, target: None, roles: Vec::new(), state: None }
}

/// The strokes of `place` that cover lines `from` to `to` (a stroke from
/// line a to line b covers the rows between them). However a renderer
/// splits a column into segments, the stretch over those lines is drawn by
/// the segments covering it.
pub fn stroke(place: &str, from: usize, to: usize) -> Sel {
    Sel { place: place.to_owned(), from, to, kind: Kind::Stroke, target: None, roles: Vec::new(), state: None }
}

/// The arrows from `from` to `to` on line `line`.
pub fn arrow(from: &str, to: &str, line: usize) -> Sel {
    mark(from, line, Kind::Arrow).to(to)
}

impl Sel {
    /// Only arms (`branch_line`) or, with `Kind::Trunk`, only trunk strokes.
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// An arrow's (or `fn` logo's) destination.
    pub fn to(mut self, target: &str) -> Self {
        self.target = Some(target.to_owned());
        self
    }

    /// Only marks that state an effect of `role` (several: all of them).
    pub fn with(mut self, role: Role) -> Self {
        self.roles.push(role);
        self
    }

    /// Only strokes or brackets in this `data-rv-state` (a state both
    /// renderers name the same way, e.g. `full_privilege_gray`).
    pub fn state(mut self, state: &str) -> Self {
        self.state = Some(state.to_owned());
        self
    }

    fn admits(&self, m: &Mark) -> bool {
        if m.label != self.place || !self.kind.admits(&m.kind) {
            return false;
        }
        if self.target.as_ref().is_some_and(|t| m.to_label.as_deref() != Some(t.as_str())) {
            return false;
        }
        if self.state.as_ref().is_some_and(|s| m.state.as_deref() != Some(s.as_str())) {
            return false;
        }
        let lines = if self.kind.spans() {
            m.line <= self.from && m.line_end >= self.to
        } else {
            m.line == self.from
        };
        lines && self.roles.iter().all(|&r| m.states(r))
    }

    pub fn select(&self, svg: &str) -> Vec<Mark> {
        marks(svg).into_iter().filter(|m| self.admits(m)).collect()
    }

    /// The tooltips of the selected marks.
    pub fn tips(&self, svg: &str) -> Vec<String> {
        self.select(svg).into_iter().map(|m| m.tip).collect()
    }
}

impl std::fmt::Display for Sel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} of {}", self.kind, self.place)?;
        if let Some(t) = &self.target {
            write!(f, "→{t}")?;
        }
        if self.from == self.to { write!(f, " on L{}", self.from)? } else { write!(f, " over L{}-{}", self.from, self.to)? }
        if let Some(s) = &self.state {
            write!(f, " ({s})")?;
        }
        if !self.roles.is_empty() {
            write!(f, " stating {:?}", self.roles)?;
        }
        Ok(())
    }
}

/// `check_review_tip` by identity: some selected mark states every
/// `must_contain` text, and no selected mark states a `must_not_contain`
/// one.
pub fn check_tip(svg: &str, sel: &Sel, must_contain: &[&str], must_not_contain: &[&str]) {
    let marks = sel.select(svg);
    assert!(marks.iter().any(|m| must_contain.iter().all(|t| m.tip.contains(t))),
        "{sel} must explain {must_contain:?}, got {:?}", marks.iter().map(|m| (&m.id, &m.tip)).collect::<Vec<_>>());
    for m in &marks {
        assert!(!must_not_contain.iter().any(|t| m.tip.contains(t)), "{sel} ({}): {}", m.id, m.tip);
    }
}

/// The legacy id prefix a corpus test names (`s@L12:dot:move`,
/// `r@L7-:line:`, `f>a@L5:arrow:move`, `pair.1@L4-7:line:`), read as an
/// identity selection: the place, the source line(s), the kind, and (after
/// the kind) the effect the mark states. The prefix is only parsed, never
/// matched against ids, so it selects the same marks under both renderers.
///
/// Read as follows. A trailing `-` or `-N` after the line is a stroke that
/// starts at that line (ending at N when given); a stroke of one renderer
/// that is split where the other's is not is found by the stretch it
/// covers. A bare `LN` names every mark of the place that starts on line N.
/// After a `dot`, `+`-joined event names become the roles they belong to
/// (`Role::events`); an event with no role of its own (a renderer-private
/// name) adds no constraint. After a stroke, a `#n` suffix is dropped and the
/// rest is the `data-rv-state`.
///
/// `None` when the prefix is not of this form (the caller then falls back to
/// the id prefix).
pub fn legacy(svg: &str, prefix: &str) -> Option<Vec<Mark>> {
    let (head, rest) = prefix.split_once("@L")?;
    let (var, to) = match head.split_once('>') {
        Some((v, t)) if !t.is_empty() => (v, Some(t)),
        _ => (head, None),
    };
    if var.is_empty() {
        return None;
    }
    let mut it = rest.splitn(3, ':');
    let lines = it.next()?;
    let kind = it.next();
    let tail = it.next().unwrap_or("");
    fn digits(s: &str) -> Option<(usize, &str)> {
        let n = s.chars().take_while(char::is_ascii_digit).count();
        if n == 0 { None } else { Some((s[..n].parse().ok()?, &s[n..])) }
    }
    let (from, after) = digits(lines)?;
    let (to_line, dashed) = match after.strip_prefix('-') {
        Some(r) => (digits(r).map(|(n, _)| n), true),
        None if after.is_empty() => (None, false),
        None => return None,
    };
    let kind = match kind {
        None | Some("") => None,
        Some("dot") => Some(Kind::Dot),
        Some("line") | Some("branch_line") => Some(Kind::Stroke),
        Some("bracket") => Some(Kind::Bracket),
        Some("arrow") => Some(Kind::Arrow),
        Some("call") => Some(Kind::Call),
        Some("fn") => Some(Kind::Fn),
        Some("note") => Some(Kind::Note),
        Some("stop_bar") => Some(Kind::StopBar),
        Some(_) => return None,
    };
    let all = marks(svg);
    let roles: Vec<Role> = if kind == Some(Kind::Dot) || kind == Some(Kind::Arrow) {
        let all_roles = [Role::Init, Role::Move, Role::Copy, Role::Borrow, Role::BorrowEnd, Role::HoldEnd, Role::Drop,
            Role::ScopeEnd, Role::TempDrop, Role::Fork, Role::Join];
        tail.split('+').filter(|e| !e.is_empty())
            .filter_map(|e| all_roles.iter().copied().find(|r| r.events().first() == Some(&e)).or_else(|| all_roles.iter().copied().find(|r| r.events().contains(&e))))
            .collect()
    } else {
        Vec::new()
    };
    let state = if matches!(kind, Some(Kind::Stroke) | Some(Kind::Bracket)) {
        let s = tail.split('#').next().unwrap_or("");
        if s.is_empty() { None } else { Some(s.to_owned()) }
    } else {
        None
    };
    let want = |m: &Mark, starts: bool| -> bool {
        if m.label != var || to.is_some_and(|t| m.to_label.as_deref() != Some(t)) {
            return false;
        }
        if let Some(k) = kind {
            if !k.admits(&m.kind) {
                return false;
            }
        }
        if state.as_ref().is_some_and(|s| m.state.as_deref() != Some(s.as_str())) {
            return false;
        }
        let spans = matches!(m.kind.as_str(), "line" | "branch_line" | "bracket");
        let lines_ok = if !spans {
            m.line == from
        } else if starts {
            m.line == from && to_line.is_none_or(|t| m.line_end == t)
        } else {
            m.line <= from && m.line_end >= to_line.unwrap_or(from + usize::from(dashed))
        };
        lines_ok && roles.iter().all(|&r| m.states(r))
    };
    let exact: Vec<Mark> = all.iter().filter(|m| want(m, true)).cloned().collect();
    if !exact.is_empty() || !dashed || kind.is_none() {
        return Some(exact);
    }
    let covering: Vec<Mark> = all.iter().filter(|m| want(m, false)).cloned().collect();
    if !covering.is_empty() { return Some(covering); }
    // A line has a piece from each mark on it to the next: those in the stretch.
    let end = to_line.unwrap_or(from + 1);
    Some(all.into_iter().filter(|m| matches!(m.kind.as_str(), "line" | "branch_line") && m.label == var && m.line < end && from < m.line_end
        && kind == Some(Kind::Stroke) && state.as_ref().is_none_or(|s| m.state.as_deref() == Some(s.as_str()))).collect())
}

/// Whether the figure is the single-source renderer's (it writes
/// `data-rv-site` / `data-rv-effect` compiler identities).
pub fn has_compiler_ids(svg: &str) -> bool {
    svg.contains("data-rv-site=\"") || svg.contains("data-rv-effect=\"")
}
