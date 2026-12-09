//! S5d (CR67): the per-mark half of the teaching-contract check, read from
//! the final SVG.
//!
//! The renderer calls no requirement hook for a mark. In contract mode
//! (`RV3_CONTRACT=1`) each mark it paints carries, beside its other
//! identity attributes, a `data-rv-mark` handle: the model identities of
//! what the mark stands for (its body, its column, its leg and model rows,
//! the model boundaries a dot draws and their MIR locations, a stroke's
//! permission, an arrow's model arrow and record). Nothing in a handle is
//! wording. After the SVG is serialized, `ContractState::marks_from_svg`
//! finds every handle in it and derives the mark's requirements from the
//! fact model for that identity. A mark the SVG doesn't show owes nothing;
//! one it shows is judged wherever its handle went (`merge_identity` keeps
//! a merged mark's handles, one record each).

use super::*;
use crate::facts::draw_model::{BranchId, Leg, Permission};
use rustc_middle::mir::{BasicBlock, Location};

/// What a mark stands for, by model identity (`data-rv-mark`, one token).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MarkHandle {
    /// A dot of column `hash` on `leg` at model row `row`: the place's
    /// boundaries it draws (`(false, i)`: `PlaceModel::boundaries[i]`;
    /// `(true, j)`: tr3's j-th transfer of a part drawn on the column,
    /// `part_transfer_boundaries`) and its MIR locations (`SingleDot::at`).
    /// `scope_note`: a scope note was appended to it (the binding's scope
    /// end, stated on this dot: it owes "goes out of scope").
    Dot { body: u32, hash: u64, leg: Leg, row: usize, members: Vec<(bool, usize)>, at: Vec<Location>, scope_note: bool },
    /// A stroke (a line, a branch line, a reference's bracket) of column
    /// `hash` on `leg` from model row `row` to `end`, in the model's
    /// permission `state` (none: its cell's), or an inactive arm's lane,
    /// whose path label is `inactive`.
    Stroke { body: u32, hash: u64, leg: Leg, row: usize, end: usize, state: Option<Permission>, inactive: Option<String> },
    /// An arm's stop bar on column `hash`.
    Stop { body: u32, hash: u64 },
    /// An arrow: its model arrow (`BodyModel::arrows`), or for an arrow the
    /// pass derives from the model (a call's result into a temporary, a
    /// field carried by its whole) its kind; its record
    /// (`BodyModel::arrow_records`); its ends as the arrow pass names them;
    /// whether it draws a copy.
    Arrow { body: u32, arrow: ArrowRef, rec: Option<usize>, from: String, to: String, copied: bool },
    /// A parameter's arrow from the caller.
    Param { body: u32, name: String },
    /// A dot made for a margin statement homed on the column (a transfer's
    /// or a drop's note, D46): no per-mark requirement; the census items
    /// homed there judge what it states. Its record places it in its body.
    Note { body: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ArrowRef { Model(usize), Move, Copy }

const INITS: [&str; 10] = ["own", "maybe", "partly", "moved", "unassigned", "dropped", "imaginary", "uninit", "none", "borrowed"];

/// A handle field: percent-encoded, so a token has no space, `;`, `=`,
/// `,` or markup.
fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '%' => out.push_str("%25"), ' ' => out.push_str("%20"), ';' => out.push_str("%3B"), '=' => out.push_str("%3D"),
            ',' => out.push_str("%2C"), '&' => out.push_str("%26"), '<' => out.push_str("%3C"), '>' => out.push_str("%3E"),
            '"' => out.push_str("%22"), '\'' => out.push_str("%27"), _ => out.push(c),
        }
    }
    out
}

fn dec(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { out.push(v); i += 3; continue; }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

fn leg_str(leg: &Leg) -> String { leg.to_string() }

fn parse_leg(s: &str) -> Option<Leg> {
    if s.is_empty() { return Some(Leg::default()); }
    s.split('/').map(|arm| {
        let (b, i) = arm.split_once('.')?;
        Some((BranchId(b.parse().ok()?), i.parse().ok()?))
    }).collect::<Option<Vec<_>>>().map(Leg)
}

fn loc_str(at: &Location) -> String { format!("{}.{}", at.block.as_usize(), at.statement_index) }

fn parse_loc(s: &str) -> Option<Location> {
    let (b, i) = s.split_once('.')?;
    Some(Location { block: BasicBlock::from_usize(b.parse().ok()?), statement_index: i.parse().ok()? })
}

fn perm_str(p: &Permission) -> String {
    let b = |x: bool| if x { '1' } else { '0' };
    format!("{}.{}{}{}{}{}", p.init, b(p.partial), b(p.shared), b(p.mutable), match p.reference_live { None => 'n', Some(true) => '1', Some(false) => '0' }, b(p.reserved))
}

fn parse_perm(s: &str) -> Option<Permission> {
    let (init, flags) = s.split_once('.')?;
    let init = *INITS.iter().find(|i| **i == init)?;
    let f: Vec<char> = flags.chars().collect();
    if f.len() != 5 { return None; }
    Some(Permission { init, partial: f[0] == '1', shared: f[1] == '1', mutable: f[2] == '1',
        reference_live: match f[3] { 'n' => None, c => Some(c == '1') }, reserved: f[4] == '1' })
}

fn list<T>(items: &[T], f: impl Fn(&T) -> String) -> String { items.iter().map(f).collect::<Vec<_>>().join(",") }

impl MarkHandle {
    /// The handle's `data-rv-mark` token.
    pub(crate) fn token(&self) -> String {
        let fields: Vec<(&str, String)> = match self {
            Self::Dot { body, hash, leg, row, members, at, scope_note } => vec![("k", "dot".into()), ("b", body.to_string()), ("h", hash.to_string()),
                ("g", leg_str(leg)), ("r", row.to_string()), ("m", list(members, |(part, i)| if *part { format!("p{i}") } else { i.to_string() })), ("at", list(at, loc_str)), ("s", if *scope_note { "1" } else { "0" }.into())],
            Self::Stroke { body, hash, leg, row, end, state, inactive } => {
                let mut v = vec![("k", "stroke".into()), ("b", body.to_string()), ("h", hash.to_string()), ("g", leg_str(leg)),
                    ("r", row.to_string()), ("e", end.to_string())];
                if let Some(p) = state { v.push(("p", perm_str(p))); }
                if let Some(i) = inactive { v.push(("i", i.clone())); }
                v
            }
            Self::Stop { body, hash } => vec![("k", "stop".into()), ("b", body.to_string()), ("h", hash.to_string())],
            Self::Arrow { body, arrow, rec, from, to, copied } => {
                let mut v = vec![("k", "arrow".into()), ("b", body.to_string()), ("a", match arrow {
                    ArrowRef::Model(i) => i.to_string(), ArrowRef::Move => "move".into(), ArrowRef::Copy => "copy".into() })];
                if let Some(r) = rec { v.push(("rec", r.to_string())); }
                v.push(("f", from.clone()));
                v.push(("t", to.clone()));
                if *copied { v.push(("c", "1".into())); }
                v
            }
            Self::Param { body, name } => vec![("k", "param".into()), ("b", body.to_string()), ("n", name.clone())],
            Self::Note { body } => vec![("k", "note".into()), ("b", body.to_string())],
        };
        fields.into_iter().map(|(k, v)| format!("{k}={}", enc(&v))).collect::<Vec<_>>().join(";")
    }

    pub(crate) fn parse(token: &str) -> Option<Self> {
        let fields: BTreeMap<&str, String> = token.split(';').filter_map(|f| f.split_once('=').map(|(k, v)| (k, dec(v)))).collect();
        let get = |k: &str| fields.get(k).cloned();
        let num = |k: &str| get(k)?.parse::<u64>().ok();
        let body = num("b")? as u32;
        Some(match get("k")?.as_str() {
            "dot" => Self::Dot { body, hash: num("h")?, leg: parse_leg(&get("g")?)?, row: num("r")? as usize,
                members: get("m")?.split(',').filter(|s| !s.is_empty()).map(|s| match s.strip_prefix('p') {
                    Some(j) => j.parse().ok().map(|j| (true, j)), None => s.parse().ok().map(|i| (false, i)) }).collect::<Option<_>>()?,
                at: get("at")?.split(',').filter(|s| !s.is_empty()).map(parse_loc).collect::<Option<_>>()?, scope_note: get("s").as_deref() == Some("1") },
            "stroke" => Self::Stroke { body, hash: num("h")?, leg: parse_leg(&get("g")?)?, row: num("r")? as usize, end: num("e")? as usize,
                state: match get("p") { Some(p) => Some(parse_perm(&p)?), None => None }, inactive: get("i") },
            "stop" => Self::Stop { body, hash: num("h")? },
            "arrow" => Self::Arrow { body, arrow: match get("a")?.as_str() { "move" => ArrowRef::Move, "copy" => ArrowRef::Copy, i => ArrowRef::Model(i.parse().ok()?) },
                rec: match get("rec") { Some(r) => Some(r.parse().ok()?), None => None }, from: get("f")?, to: get("t")?, copied: get("c").is_some() },
            "param" => Self::Param { body, name: get("n")? },
            "note" => Self::Note { body },
            _ => return None,
        })
    }
}

/// One element of the final SVG: its `data-*` attributes (the tooltip's
/// aside), as written (entities kept).
struct SvgElement { attrs: BTreeMap<String, String> }

impl SvgElement {
    fn get(&self, name: &str) -> Option<&str> { self.attrs.get(name).map(String::as_str) }
}

/// Every element of `svg` with a `data-rv-mark` handle.
fn marked_elements(svg: &str) -> Vec<SvgElement> {
    const KEY: &str = " data-rv-mark=\"";
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = svg[from..].find(KEY).map(|i| from + i) {
        let start = svg[..i].rfind('<').unwrap_or(0);
        // The tag's end: the first `>` outside a quoted value.
        let mut quoted = false;
        let mut end = svg.len();
        for (j, c) in svg[start..].char_indices() {
            match c { '"' => quoted = !quoted, '>' if !quoted => { end = start + j; break } _ => {} }
        }
        let tag = &svg[start..end];
        let mut attrs = BTreeMap::new();
        let mut rest = tag;
        while let Some(eq) = rest.find("=\"") {
            let name = rest[..eq].rsplit(|c: char| c.is_whitespace()).next().unwrap_or("").to_owned();
            let value_start = eq + 2;
            let Some(len) = rest[value_start..].find('"') else { break };
            if name.starts_with("data-") { attrs.insert(name, rest[value_start..value_start + len].to_owned()); }
            rest = &rest[value_start + len + 1..];
        }
        out.push(SvgElement { attrs });
        from = end.max(i + KEY.len());
    }
    out
}

/// An attribute value as written in the SVG, entities decoded once.
fn unescape(v: &str) -> String {
    v.replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

impl ContractState {
/// Builds every mark record from the final timeline SVG (see the module
/// comment): the per-mark requirements of each handle the SVG carries.
pub(crate) fn marks_from_svg(&mut self, svg: &str, vd: &VisualizationData, bodies: &[SingleBody]) {
    if !self.enabled() { return; }
    let body_cols = BodyColumns::from_registration(vd);
    let svg_rows = vd.svg_rows();
    let display = svg_rows.first_svg_rows();
    let source_to_panel: BTreeMap<usize, usize> = display.iter().map(|(line, row)| (line.0, svg_rows.panel_line(*row).0)).collect();
    let stated_cleanup: std::cell::RefCell<BTreeSet<EffectId>> = Default::default();
    let stated_staged: std::cell::RefCell<StatedStaged> = Default::default();
    let mut unresolved = Vec::new();
    // (Each record's element, by its index in the records: the record is
    // that element's, keyed as the SVG shows it.)
    let mut shown: Vec<(usize, SvgKey)> = Vec::new();
    // (One record per handle per mark: an arrow or a stroke is drawn as
    // several elements, each carrying the handle.)
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for el in marked_elements(svg) {
        let line: usize = el.get("data-rv-line").and_then(|l| l.parse().ok()).unwrap_or(0);
        let line_end: usize = el.get("data-rv-line-end").and_then(|l| l.parse().ok()).unwrap_or(line);
        let first = self.out.marks.len();
        let key = SvgKey::of(&el);
        for (n, token) in el.get("data-rv-mark").unwrap_or("").split(' ').filter(|t| !t.is_empty()).enumerate() {
            let token = unescape(token);
            if !seen.insert((token.clone(), key.id())) { continue; }
            let Some(handle) = MarkHandle::parse(&token) else { unresolved.push(format!("unparsed:{token}")); continue };
            // (A handle is judged on its own kind of mark only: an arrow the
            // drawing shows as a call's icon, `pass_by_*_reference`, has no
            // arrow mark; the transfer census judges its transfer.)
            let kind = el.get("data-rv-kind").unwrap_or("");
            let fits = match &handle {
                MarkHandle::Dot { .. } | MarkHandle::Note { .. } => kind == "dot",
                MarkHandle::Stroke { .. } => matches!(kind, "line" | "branch_line" | "bracket"),
                MarkHandle::Stop { .. } => kind == "stop_bar",
                MarkHandle::Arrow { .. } | MarkHandle::Param { .. } => kind == "arrow",
            };
            // (A bevel is the joint of two stroke pieces: it carries both
            // pieces' handles and shows the first one's text, so it is that
            // piece's mark.)
            let bevel = el.get("data-rv-part").is_some_and(|p| p.starts_with("bevel")) && n > 0;
            if !fits || bevel {
                *self.out.handles_elsewhere.entry(format!("{}@{kind}{}", token.split(';').next().unwrap_or(""), if bevel { "/bevel" } else { "" })).or_default() += 1;
                continue;
            }
            let body_ix = match &handle { MarkHandle::Dot { body, .. } | MarkHandle::Stroke { body, .. } | MarkHandle::Stop { body, .. }
                | MarkHandle::Arrow { body, .. } | MarkHandle::Param { body, .. } | MarkHandle::Note { body } => *body };
            let Some(body) = bodies.iter().find(|b| b.function.body.index.as_u32() == body_ix) else { unresolved.push(format!("no_body:{token}")); continue };
            // The column a dot, a stroke or a stop bar is on, as the
            // renderer registered it (`render_with`).
            let column = |hash: u64| -> Option<(ResourceAccessPoint, &crate::facts::draw_model::PlaceModel)> {
                let rap = &vd.timelines.get(&hash)?.resource_access_point;
                let (place, _) = body.model.column_place(vd.column_places.get(&hash).map_or(&[], Vec::as_slice), vd.synthetic_places.get(&hash))?;
                Some((typed_rap(rap, &vd.state_table, body, Some(place)), place))
            };
            macro_rules! ctx { ($rap:expr, $place:expr) => { Ctx { body, table: &vd.state_table, rap: $rap, place: $place, source_to_panel: &source_to_panel,
                stated_ends: Default::default(), exit_conditions: Default::default(), stated_effects: Default::default(), identity_ends: Default::default(),
                cols: &body_cols, stated_cleanup: &stated_cleanup, stated_staged: &stated_staged, part: Default::default() } } }
            match handle {
                MarkHandle::Dot { hash, leg, row, members, at, scope_note, .. } => {
                    let Some((rap, place)) = column(hash) else { unresolved.push(format!("no_column:{token}")); continue };
                    let ctx = ctx!(&rap, place);
                    let parts = if members.iter().any(|(part, _)| *part) {
                        part_transfer_boundaries(body, place, &|p: &crate::facts::PlaceId| body_cols.column_for_place(body.function.body, p).is_some())
                    } else { Vec::new() };
                    let members: Vec<&ModelBoundary> = members.iter().filter_map(|&(part, i)| if part { parts.get(i).map(|(b, _)| b) } else { place.boundaries.get(i) }).collect();
                    // (Less the checker-only end tags, T5's: they state nothing.)
                    let events: Vec<&str> = el.get("data-rv-event").unwrap_or("").split(' ')
                        .filter(|e| !e.is_empty() && !matches!(*e, "runs_no_further" | "exits_only")).collect();
                    let at: BTreeSet<Location> = at.into_iter().collect();
                    self.dot(&ctx, &leg, row, line, hash, &events, &at, &members);
                    // (A scope note appended to it states the binding's scope end.)
                    if scope_note { if let Some(m) = self.out.marks.last_mut() { scope_end_owed(m); } }
                }
                MarkHandle::Stroke { hash, leg, row, end, state, inactive, .. } => {
                    let Some((rap, place)) = column(hash) else { unresolved.push(format!("no_column:{token}")); continue };
                    let ctx = ctx!(&rap, place);
                    let elem = match el.get("data-rv-kind") { Some("bracket") => rv_attrs::BRACKET, Some("branch_line") => rv_attrs::BRANCH_LINE, _ => rv_attrs::LINE };
                    let detail = el.get("data-rv-state").unwrap_or("").to_owned();
                    self.stroke(&ctx, elem, &leg, row, end, state.as_ref(), detail, (line, line_end), hash, inactive.as_deref());
                }
                MarkHandle::Stop { hash, .. } => {
                    let Some((rap, place)) = column(hash) else { unresolved.push(format!("no_column:{token}")); continue };
                    let ctx = ctx!(&rap, place);
                    self.stop_bar(&ctx, line, hash);
                }
                MarkHandle::Arrow { arrow, rec, from, to, copied, .. } => {
                    let rec = rec.and_then(|r| body.model.arrow_records.get(r));
                    let derived;
                    let arrow = match arrow {
                        ArrowRef::Model(i) => match body.model.arrows.get(i) { Some(a) => a, None => { unresolved.push(format!("no_arrow:{token}")); continue } },
                        // (A derived arrow's ends are the arrow pass's: only
                        // its kind is read, beside its record.)
                        ArrowRef::Move => { derived = Arrow::Move { from: Endpoint::Caller, to: Endpoint::Caller, row: 0 }; &derived }
                        ArrowRef::Copy => { derived = Arrow::Copy { from: Endpoint::Caller, to: Endpoint::Caller, row: 0 }; &derived }
                    };
                    self.arrow(body, arrow, rec, &from, &to, line, copied, &vd.state_table);
                }
                MarkHandle::Param { name, .. } => self.param_arrow(body, &name, line),
                MarkHandle::Note { .. } => self.out.marks.push(Mark { elem: rv_attrs::DOT, line, fn_line: body.fn_line, kinds: vec!["dot:note"], ..Default::default() }),
            }
        }
        shown.extend((first..self.out.marks.len()).map(|i| (i, key.clone())));
    }
    self.out.unresolved_marks.extend(unresolved);
    // (A transport the renderer attached to its exact carrying mark,
    // `transport_census`: owed by that mark.)
    for (fn_line, var, line, hash, detail, note, required) in self.out.carrying.clone() {
        if note.is_some() { continue; }
        if let Some(mark) = self.out.marks.iter_mut().find(|m| m.fn_line == fn_line && m.var == var && m.line == line
            && m.hash == hash && m.detail == detail && m.elem == rv_attrs::DOT) {
            if !mark.required.contains(&required) { mark.required.push(required); }
        }
    }
    let new = std::mem::take(&mut self.out.marks);
    // (D53: a whole parameter's arrival is drawn where the final SVG has its
    // arrow from the caller; else its entry dot's sentences state it.)
    for c in self.out.census.iter_mut().filter(|c| c.rule == "CENSUS.TRANSFER" && c.token.as_deref().is_some_and(|t| t.starts_with("param:"))) {
        let var = c.to.clone().unwrap_or_default();
        let line = c.lines.first().copied().unwrap_or(0);
        let arrow = new.iter().any(|m| m.fn_line == c.fn_line && m.kinds.contains(&"arrow:param") && m.to.as_deref() == Some(var.as_str()));
        let status = if arrow { "drawn" } else { "folded:statement" };
        c.status = Some(format!("param {status}"));
        c.disposition = Some(if arrow { "emitted".to_owned() } else { status.to_owned() });
        for r in c.roles.iter_mut() {
            r.stated.clear();
            if arrow { let n = r.names[0].clone(); r.stated.push(("arrow".to_owned(), var.clone(), line, n)); }
        }
    }
    let mut new = new;
    for (i, key) in shown { if let Some(m) = new.get_mut(i) { key.apply(m); } }
    self.out.marks = new;
}
}

/// An element's key as the coverage check reads it from the SVG
/// (`common::contract::svg_marks`): its record is that element's.
#[derive(Clone)]
struct SvgKey { var: String, to: Option<String>, line: usize, line_end: Option<usize>, detail: String, hash: Option<u64>, leg: Option<String>, ordinal: usize }

impl SvgKey {
    fn id(&self) -> String { format!("{}|{:?}|{}|{:?}|{}|{:?}|{:?}|{}", self.var, self.to, self.line, self.line_end, self.detail, self.hash, self.leg, self.ordinal) }

    fn of(el: &SvgElement) -> Self {
        let get = |n: &str| el.get(n).map(unescape);
        SvgKey {
            var: get("data-rv-label").or_else(|| get("data-rv-var")).unwrap_or_default(),
            to: get("data-rv-to-label").or_else(|| get("data-rv-to")),
            line: el.get("data-rv-line").and_then(|l| l.parse().ok()).unwrap_or(0),
            line_end: el.get("data-rv-line-end").and_then(|l| l.parse().ok()),
            detail: get("data-rv-event").or_else(|| get("data-rv-state")).unwrap_or_default().split(' ')
                .filter(|e| !matches!(*e, "runs_no_further" | "exits_only")).collect::<Vec<_>>().join(" "),
            hash: el.get("data-hash").and_then(|h| h.parse().ok()),
            leg: get("data-rv-leg"),
            ordinal: get("data-rv-id").and_then(|id| id.split('/').next().and_then(|b| b.rsplit_once('#')).and_then(|(_, n)| n.parse().ok())).unwrap_or(1),
        }
    }

    fn apply(&self, m: &mut Mark) {
        m.var = self.var.clone();
        if m.elem == rv_attrs::ARROW { m.to = self.to.clone(); }
        m.line = self.line;
        m.line_end = self.line_end;
        m.ordinal = Some(self.ordinal);
        m.detail = self.detail.clone();
        if self.hash.is_some() { m.hash = self.hash; }
        if m.elem != rv_attrs::BRACKET && m.elem != rv_attrs::ARROW && m.elem != rv_attrs::DOT && m.elem != rv_attrs::STOP_BAR { m.leg = self.leg.as_deref().and_then(marks_leg); }
    }
}

fn marks_leg(s: &str) -> Option<Leg> { parse_leg(s) }

/// `scope_end_stated`'s rule: the dot owes "goes out of scope" and may say so.
fn scope_end_owed(m: &mut Mark) {
    if !m.kinds.contains(&"dot:drop") { m.kinds.push("dot:drop"); }
    let q = req("DROP.R1", "dot:drop", "scope_end", &[]);
    if !m.required.contains(&q) { m.required.push(q); m.required.sort(); }
    m.forbidden.retain(|q| !(q.rule == "DROP.F2" && q.fact == "out_of_scope"));
}

