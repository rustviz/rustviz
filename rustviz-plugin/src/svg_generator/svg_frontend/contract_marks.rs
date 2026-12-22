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
use crate::facts::permission::Permission;
use crate::facts::draw_model::{BranchId, Leg};
use rustc_middle::mir::{BasicBlock, Location};

/// What a mark stands for, by model identity (`data-rv-mark`, one token).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MarkHandle {
    /// A dot of column `hash` on `leg` at model row `row`: the place's
    /// boundaries it draws (`(false, i)`: `PlaceModel::boundaries[i]`;
    /// `(true, j)`: tr3's j-th transfer of a part drawn on the column,
    /// `part_transfer_boundaries`) and its MIR locations (`SingleDot::at`).
    /// (S5e: a scope note appended to it is no flag here: the note's
    /// statement carries the binding's `scope:<local>` tag.)
    Dot { body: u32, hash: u64, leg: Leg, row: usize, members: Vec<(bool, usize)>, at: Vec<Location> },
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

use crate::facts::availability::Init;
const INITS: [Init; 6] = [Init::Own, Init::Maybe, Init::Partly, Init::Moved, Init::Unassigned, Init::Departed];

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
    let init = *INITS.iter().find(|i| i.as_str() == init)?;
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
            Self::Dot { body, hash, leg, row, members, at } => vec![("k", "dot".into()), ("b", body.to_string()), ("h", hash.to_string()),
                ("g", leg_str(leg)), ("r", row.to_string()), ("m", list(members, |(part, i)| if *part { format!("p{i}") } else { i.to_string() })), ("at", list(at, loc_str))],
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
                at: get("at")?.split(',').filter(|s| !s.is_empty()).map(parse_loc).collect::<Option<_>>()? },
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

/// geo7c: every stroke the final SVG draws, by its column (the stroke
/// handle's `h`, `MarkHandle::Stroke`; the element's `data-hash` for an
/// exit stub, which carries no handle): a line, a branch line (an inactive
/// arm's dashed lane, a fork's diagonal and an exit's stub included) or a
/// reference's bracket. A jump stroke (`data-rv-jump`, D15) is marked
/// so.
pub(crate) fn drawn_strokes(svg: &str) -> BTreeMap<u64, Vec<crate::facts::draw_model::cells::DrawnStroke>> {
    use crate::facts::draw_model::cells::DrawnStroke;
    let mut out: BTreeMap<u64, Vec<DrawnStroke>> = BTreeMap::new();
    let mut add = |hash: u64, stroke: DrawnStroke| {
        let list = out.entry(hash).or_default();
        if !list.contains(&stroke) { list.push(stroke); }
    };
    for el in marked_elements(svg) {
        if !matches!(el.get("data-rv-kind").unwrap_or(""), "line" | "branch_line" | "bracket") { continue; }
        let jump = el.get("data-rv-jump") == Some("true");
        for token in el.get("data-rv-mark").unwrap_or("").split(' ').filter(|t| !t.is_empty()) {
            let Some(MarkHandle::Stroke { hash, leg, row, end, state, .. }) = MarkHandle::parse(&unescape(token)) else { continue };
            add(hash, DrawnStroke { lane: leg, from: row.min(end), to: row.max(end), jump, holds: state.as_ref().is_none_or(Permission::has_value) });
        }
    }
    // (geo7a2's exit stubs: one row's stroke from the lane the exit leaves
    // to the exit's mark, on the stub's own lane, in a state that holds the
    // value the exit ends.)
    for el in elements_with(svg, " data-rv-exit-stub=\"true\"") {
        let num = |k: &str| el.get(k).and_then(|v| v.parse::<usize>().ok());
        let (Some(hash), Some(lane), Some(row)) = (el.get("data-hash").and_then(|h| h.parse::<u64>().ok()),
            el.get("data-rv-leg").and_then(parse_leg), num("data-rv-line")) else { continue };
        let end = num("data-rv-line-end").unwrap_or(row);
        add(hash, DrawnStroke { lane, from: row.min(end), to: row.max(end), jump: false, holds: true });
    }
    out
}

/// One element of the final SVG: its `data-*` attributes (the tooltip's
/// aside), as written (entities kept).
struct SvgElement { attrs: BTreeMap<String, String> }

impl SvgElement {
    fn get(&self, name: &str) -> Option<&str> { self.attrs.get(name).map(String::as_str) }
}

/// Every element of `svg` with a `data-rv-mark` handle.
fn marked_elements(svg: &str) -> Vec<SvgElement> { elements_with(svg, " data-rv-mark=\"") }

/// Every element of `svg` with the attribute `key` (` name="`).
fn elements_with(svg: &str, key: &str) -> Vec<SvgElement> {
    let key_len = key.len();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = svg[from..].find(key).map(|i| from + i) {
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
        from = end.max(i + key_len);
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
    // (S5e: where the final SVG draws each body's dots and each model
    // arrow, for `homes_from_svg`.)
    let mut dot_lines: BTreeSet<(u32, usize)> = BTreeSet::new();
    let mut arrow_lines: Vec<(u32, usize, usize)> = Vec::new();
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
            match &handle {
                MarkHandle::Dot { .. } | MarkHandle::Note { .. } => { dot_lines.insert((body_ix, line)); }
                MarkHandle::Arrow { arrow: ArrowRef::Model(i), .. } => arrow_lines.push((body_ix, *i, line)),
                _ => {}
            }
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
                MarkHandle::Dot { body: body_u32, hash, leg, row, members, at } => {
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
                    // (S5e, item 2: each event requirement's effect tags.)
                    let first_new = self.out.marks.len().saturating_sub(1);
                    if let Some(m) = self.out.marks.get_mut(first_new).filter(|_| first_new >= first) {
                        for (rule, role) in [("MOVE.R1", Fx::Move), ("COPY.R1", Fx::Copy), ("LEND.R1", Fx::Borrow), ("DROP.R2", Fx::Drop), ("REL.R1", Fx::BorrowEnd)] {
                            if !m.required.iter().any(|q| q.rule == rule) { continue; }
                            let tags: Vec<String> = body.model.effect_ids.iter().map(|(e, _)| e).filter(|e| e.role == role && at.contains(&e.occurrence.at)
                                && match &e.slot { crate::facts::draw_model::EffectSlot::Place(p) => place.locals.contains(&p.local), _ => true })
                                .map(crate::facts::draw_model::sites::effect_stmt).collect();
                            if !tags.is_empty() { m.stmts.insert(rule, tags); }
                        }
                    }
                    // (S5e: what its statements carry, `data-rv-stmt`. A scope
                    // note on it, tagged `scope:<local>` with a local of its
                    // column, states the binding's scope end: it owes "goes
                    // out of scope". A transport's statement on it, tagged
                    // `transport:<i>`, owes the transport's clause on it.)
                    let tags = stmt_tags(el.get("data-rv-stmt").unwrap_or(""));
                    let scope_note = place.locals.iter().any(|l| tags.contains(&scope_stmt(body_u32, *l)));
                    let carried: Vec<Req> = all_transports(body).into_iter().filter(|(t, x)| tags.contains(t) && transport_runs(body, x)).map(|(_, t)| transport_req(body, &t)).collect();
                    // (S5e: nor does it claim a scope end falsely where one of
                    // its statements is tagged with a scope end of its column's
                    // binding, a drop that isn't a reassignment's or a
                    // `ScopeEnd`: an exit fold's "If the loop goes on through the
                    // `continue` at L52, o goes out of scope here", whose drop
                    // MIR places at the loop body's `}`.)
                    let scope_end_tagged = body.model.effect_ids.iter().map(|(e, _)| e)
                        .filter(|e| matches!(e.role, Fx::Drop | Fx::ScopeEnd) && matches!(&e.slot, crate::facts::draw_model::EffectSlot::Place(p) if place.locals.contains(&p.local)))
                        .filter(|e| tags.contains(&crate::facts::draw_model::sites::effect_stmt(e)))
                        .any(|e| self.with_index(body.function.body, |ix| ix.facts.values().flatten().any(|(f, occ, _)| occ.at == e.occurrence.at
                            && matches!(f, Fact::Drop { at_reassign: false, .. } | Fact::ScopeEnd { .. }))).unwrap_or(false));
                    if let Some(m) = self.out.marks.last_mut() {
                        if scope_note { scope_end_owed(m); }
                        if scope_end_tagged { m.forbidden.retain(|q| !(q.rule == "DROP.F2" && q.fact == "out_of_scope")); }
                        for q in carried { if !m.required.contains(&q) { m.required.push(q); } }
                    }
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
    self.homes_from_svg(svg, bodies, &dot_lines, &arrow_lines);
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


/// S5e: the statement tags an element's `data-rv-stmt` carries (as written
/// in the SVG: entities, then each segment's percent-encoded tokens).
fn stmt_tags(attr: &str) -> BTreeSet<String> {
    unescape(attr).split(' ').filter_map(|seg| seg.split(';').next())
        .flat_map(|tokens| tokens.split(',')).filter(|t| !t.is_empty()).map(seg_decode).collect()
}

/// A `data-rv-stmt` or `data-rv-unplaced` field, percent-decoded.
fn seg_decode(field: &str) -> String {
    field.replace("%20", " ").replace("%2C", ",").replace("%3B", ";").replace("%7C", "|").replace("%22", "\"").replace("%26", "&")
        .replace("%3C", "<").replace("%3E", ">").replace("%27", "'").replace("%0A", "\n").replace("%25", "%")
}

/// Every value of attribute `name` in `svg`, as written.
fn attr_values<'s>(svg: &'s str, name: &str) -> Vec<&'s str> {
    let key = format!(" {name}=\"");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = svg[from..].find(&key).map(|i| from + i + key.len()) {
        let Some(len) = svg[i..].find('"') else { break };
        out.push(&svg[i..i + len]);
        from = i + len;
    }
    out
}

/// One statement the final SVG declares unplaced (`data-rv-unplaced`,
/// `single::declare_unplaced`): left out as implied by a caller's mark
/// (`by`), or with no home.
struct Unplaced { body: u32, line: usize, kind: String, why: String, tokens: Vec<String>, by: Option<Home>, text: String }

fn parse_unplaced(entry: &str) -> Option<Unplaced> {
    let f: Vec<String> = entry.split(';').map(seg_decode).collect();
    let [mode, body, line, kind, why, tokens, elem, var, by_line, at, inside, text] = f.as_slice() else { return None };
    let elem: &'static str = match elem.as_str() { "dot" => "dot", "fn" => "fn", "line" => "line", "header" => "header", "call" => "call", _ => "" };
    let by = (mode == "implied").then(|| Home { elem, var: var.clone(), line: by_line.parse().unwrap_or(0),
        at: at.parse().ok(), inside: (!inside.is_empty()).then(|| inside.clone()) });
    Some(Unplaced { body: body.parse().ok()?, line: line.parse().ok()?, kind: kind.clone(), why: why.clone(),
        tokens: tokens.split(',').filter(|t| !t.is_empty()).map(seg_decode).collect(), by, text: text.clone() })
}

impl ContractState {
/// S5e: where each census item's statement went, read from the final SVG
/// alone (was the renderer's home and no-home records). A statement is
/// found by its tag (`data-rv-stmt`), by the checker; this pass reads what
/// the SVG declares it left out on purpose (`data-rv-unplaced` on the
/// timeline: a statement with no home, D46.4, or one a caller's mark
/// implies, D58.4) and where it draws each body's dots and arrows:
/// - a drop, a loan end or a call result whose statement is declared
///   unplaced is the `no_home` limitation;
/// - a transport so declared: `no_home`, or `omitted:implied_by` its mark;
///   a transfer or a call result folded only into such transports reads as
///   it did with none placed (`fallback`, the producer's targets dropped);
/// - a `_` parameter's arrival: likewise, by its `wild:<position>` tag;
/// - a note no statement of which is in the SVG: `no_home` where declared,
///   and a loop's D58.4 and vfix8 exemptions by the dots the SVG draws;
/// - a drawn transfer: the line its arrow is drawn on.
fn homes_from_svg(&mut self, svg: &str, bodies: &[SingleBody], dot_lines: &BTreeSet<(u32, usize)>, arrow_lines: &[(u32, usize, usize)]) {
    let present: BTreeSet<String> = attr_values(svg, "data-rv-stmt").into_iter().flat_map(stmt_tags).collect();
    let unplaced: Vec<Unplaced> = attr_values(svg, "data-rv-unplaced").into_iter()
        .flat_map(|v| unescape(v).split(' ').filter(|e| !e.is_empty()).filter_map(parse_unplaced).collect::<Vec<_>>()).collect();
    let fn_line = |b: u32| bodies.iter().find(|x| x.function.body.index.as_u32() == b).map_or(0, |x| x.fn_line);
    let mut no_home: BTreeSet<&String> = BTreeSet::new();
    let mut implied: BTreeMap<&String, &Home> = BTreeMap::new();
    for u in &unplaced {
        match &u.by {
            Some(by) => {
                let token = u.tokens.iter().find_map(|t| t.split_once('#').map(|(_, t)| t).filter(|t| t.starts_with("wild:"))).map(str::to_owned);
                self.out.implied.push(Implied { fn_line: fn_line(u.body), line: u.line, kind: u.kind.clone(), class: u.why.clone(), text: u.text.clone(), token, by: by.clone() });
                for t in &u.tokens { implied.entry(t).or_insert(by); }
            }
            None => {
                self.out.no_homes.push(NoHome { fn_line: fn_line(u.body), line: u.line, kind: u.kind.clone(), text: u.text.clone(), why: u.why.clone() });
                no_home.extend(&u.tokens);
            }
        }
    }
    let unplaced_tag = |t: &String| no_home.contains(t) || implied.contains_key(t);
    self.out.unplaced_tags.extend(no_home.iter().map(|t| (*t).clone()).chain(implied.keys().map(|t| (*t).clone())));
    let census = std::mem::take(&mut self.out.census);
    let mut out = Vec::with_capacity(census.len());
    for mut c in census {
        let stmt = c.stmt.clone().unwrap_or_default();
        match c.rule {
            // (D46.4: an implied statement's drop has no home either.)
            "CENSUS.DROP" if unplaced_tag(&stmt) && c.limitation.is_none() => { c.limitation = Some("no_home"); c.unplaced_by.push(stmt.clone()); }
            "CENSUS.TRANSFER" => {
                // (A transfer folded only into transports none of which was
                // placed reads as it did with none.)
                if let Some(fallback) = c.fallback.take() {
                    let tags: Vec<&String> = c.targets.iter().filter_map(|t| t.stmt.as_ref()).collect();
                    if !tags.is_empty() && tags.iter().all(|t| unplaced_tag(t)) {
                        let same = c.effect.is_some() && c.effect == fallback.effect;
                        c = *fallback;
                        if crate::text_oracle::v2::enabled() && same && !stmt.is_empty() {
                            c.original_stmt = Some(stmt.clone());
                        }
                    }
                }
                let stmt = c.stmt.clone().unwrap_or_default();
                if c.token.as_deref().is_some_and(|t| t.starts_with("wild:")) {
                    if let Some(by) = implied.get(&stmt) {
                        c.disposition = Some(by.implied_by());
                        c.home = Some((*by).clone());
                        c.unplaced_by.push(stmt.clone());
                    } else if no_home.contains(&stmt) { c.limitation = Some("no_home"); c.unplaced_by.push(stmt.clone()); }
                } else if c.status.as_deref().is_some_and(|s| s.starts_with("end ")) && c.limitation.is_none() && unplaced_tag(&stmt) {
                    c.limitation = Some("no_home");
                    c.unplaced_by.push(stmt.clone());
                }
                // (tr2: a drawn arrow names its ends on the line the final
                // SVG draws it, a `let`'s staged value at the `let`'s finish.)
                if let (Some(id), true) = (c.effect.clone(), c.status.as_deref().is_some_and(|s| s.ends_with(" drawn") && !s.starts_with("end ") && !s.starts_with("param "))) {
                    let bix = id.body.def_index();
                    let lines: BTreeSet<usize> = bodies.iter().filter(|b| b.function.body.index.as_u32() == bix).flat_map(|b| arrow_lines.iter()
                        .filter(|(x, i, _)| *x == bix && b.model.arrows.get(*i).is_some_and(|a| b.model.records_of(a).any(|r| r.effect.as_ref() == Some(&id))))
                        .map(|(_, _, l)| *l).collect::<Vec<_>>()).collect();
                    if let Some(&line) = lines.iter().next().filter(|_| !c.lines.iter().any(|l| lines.contains(l))) {
                        c.lines = vec![line];
                        for r in c.roles.iter_mut() { for st in r.stated.iter_mut() { st.2 = line; } }
                    }
                }
            }
            "CENSUS.STORE" => {
                let tag = c.stmts.first().cloned().unwrap_or_default();
                if let Some(by) = implied.get(&tag) {
                    if c.disposition.as_deref() != Some("exempt:not_runtime") { c.disposition = Some(by.implied_by()); }
                    c.home = Some((*by).clone());
                    c.unplaced_by.push(tag.clone());
                } else if no_home.contains(&tag) { c.limitation = Some("no_home"); c.unplaced_by.push(tag.clone()); }
            }
            "CENSUS.RESULT" => {
                // (Its receipts: the producer's transports, those placed.)
                let receipts: Vec<String> = c.targets.iter().filter_map(|t| t.stmt.clone()).filter(|t| t.contains("#transport:")).collect();
                c.targets.retain(|t| t.stmt.as_ref().is_none_or(|s| !(s.contains("#transport:") && unplaced_tag(s))));
                // (Its own statement, wherever D46 put it: a temporary's
                // target only where the final SVG has it.)
                let own = c.stmts.first().cloned();
                let homed = own.as_ref().is_some_and(|t| present.contains(t));
                c.targets.retain(|t| t.stmt.as_ref().is_none_or(|s| !s.contains("#result:") || homed));
                let status = c.status.clone().unwrap_or_default();
                let status = status.split_once(' ').map_or(status.as_str(), |(_, s)| s);
                let exempt = matches!(status, "drawn" | "exempt:not_runtime" | "folded:macro_internal" | "folded:index" | "folded:deref" | "folded:for-loop" | "folded:try" | "folded:pattern");
                // (D58.4: the receipt it folds into is left out, implied by
                // the caller's mark for the call: so is it, by that mark.)
                if let Some((t, by)) = receipts.iter().find_map(|t| implied.get(t).map(|by| (t, by))).filter(|_| !homed && !exempt)
                    .filter(|_| !c.disposition.as_deref().is_some_and(|d| d.starts_with("unresolved:fold_target"))) {
                    c.disposition = Some(by.implied_by());
                    c.home = Some((*by).clone());
                    c.unplaced_by.push(t.clone());
                }
                // (D46.4: it, or the receipt it folds into, has no home.)
                let why: Vec<String> = own.iter().filter(|t| unplaced_tag(t)).chain(receipts.iter().filter(|t| no_home.contains(t))).cloned().collect();
                if !why.is_empty() { c.limitation = Some("no_home"); c.unplaced_by.extend(why); }
            }
            "NOTE.UNREACHABLE" | "NOTE.LOOP" | "NOTE.CHECKED" if !c.stmts.is_empty() => {
                let homed = c.stmts.iter().any(|t| present.contains(t));
                let why: Vec<String> = c.stmts.iter().filter(|t| no_home.contains(t)).cloned().collect();
                if !homed && !why.is_empty() { c.limitation = Some("no_home"); c.unplaced_by.extend(why); }
                if let Some(lp) = c.loop_home.take().filter(|_| !homed) {
                    let silent = lp.silent_rows.is_some_and(|rows| !rows.iter().any(|l| dot_lines.contains(&(lp.body, *l))));
                    if silent { c.disposition = Some("exempt:draws_nothing".to_owned()); }
                    else if lp.never_runs { c.disposition = Some("exempt:never_runs".to_owned()); }
                }
            }
            _ => {}
        }
        c.fallback = None;
        out.push(c);
    }
    self.out.census = out;
}
}
