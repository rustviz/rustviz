//! One constructor for text, source references and their SVG marks.
//! The caller supplies every word before this module assigns any ink.
use super::{layout::*, model::*, *};
use crate::steps::words::Claim;
use std::fmt::Write;

mod code;

type Panels = (String, String, Vec<(usize, u32)>);

pub(super) fn draw(file: &File, scene: &Scene) -> anyhow::Result<Panels> {
    let css = crate::steps::style::stylesheet();
    // A shared token has one colour in the source. Keep every
    // occurrence's identity, including distinct event numbers when
    // the same file is compiled in different modules.
    let mut links: Links = BTreeMap::new();
    for fig in &scene.figures {
        for &(s, p) in &fig.body.tokens {
            let color = match p {
                Port::Column(s) => ink(Port::Column(fig.body.groups.place(s).slot)),
                _ => ink(p),
            };
            let mut link = |a, b| {
                links
                    .entry((a, b))
                    .or_default()
                    .push((fig.body.owner, p, color))
            };
            if matches!(p, Port::Function(_)) && file.snippet(s).starts_with('[') {
                // The two brackets name one operation. Names in
                // between still have their own independent colours.
                link(s.start, s.start + 1);
                link(s.end - 1, s.end);
            } else {
                link(s.start, s.end);
            }
        }
    }
    let (source, first) = code::panel(file, scene, &css, &links);
    let mut panel = open("timeline", scene.width, scene.height, &css);
    let mut index = Index::new(file, first);
    let mut bytes = Vec::new();
    for fig in &scene.figures {
        index.prefixes = Some(&fig.body.prefixes);
        let start = panel.len();
        write!(panel, r#"<g data-rv-owner="{}">"#, fig.body.owner).unwrap();
        let content = panel.len();
        let links = &links;
        let index = &index;
        panel = drawing::one(fig.body.owner, move || {
            let mut a = Artist {
                links,
                out: &mut panel,
                index,
                fig,
                serial: 0,
            };
            a.paint();
            Ok(panel)
        })?;
        let nonempty = panel.len() > content;
        panel.push_str("</g>");
        if nonempty {
            bytes.push((panel.len() - start, fig.body.owner));
        }
    }
    panel.push_str("</svg>");
    Ok((source, panel, bytes))
}

fn open(kind: &str, width: usize, height: usize, css: &str) -> String {
    format!(
        r#"<svg width="{width}px" height="{height}px" xmlns="http://www.w3.org/2000/svg" data-rv-panel="{kind}" viewBox="0 0 {width} {height}" xml:space="preserve"><style><![CDATA[{css}]]></style>"#
    )
}

fn xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars().map(crate::steps::file::xml_char) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(c),
        }
    }
    out
}

fn hash(owner: u32, p: Port) -> String {
    match p {
        Port::Column(s) => format!("v{owner}-{s}"),
        Port::Function(i) => format!("f{owner}-{i}"),
        Port::Build(i, _) => format!("d{owner}-{i}"),
        Port::Caller => "caller".into(),
        Port::Literal => "literal".into(),
    }
}

fn ink(p: Port) -> usize {
    1 + match p {
        Port::Column(s) => s % 12,
        Port::Function(i) => (i + 3) % 12,
        Port::Build(_, n) => [5, 11, 3, 4][(n - 1) % 4],
        _ => 0,
    }
}

// UTF-8 offsets in the trace, UTF-16 offsets in the browser. Index
// the difference once, including non-BMP characters on long rows.
struct Index<'a> {
    file: &'a File,
    first: Vec<usize>,
    extra: Vec<(usize, usize)>,
    prefixes: Option<&'a BTreeMap<(usize, usize), Vec<Site>>>,
}

impl<'a> Index<'a> {
    fn new(file: &'a File, first: Vec<usize>) -> Self {
        let mut extra = vec![(0, 0)];
        let mut n = 0;
        for (start, c) in file.text.char_indices() {
            if !c.is_ascii() {
                n += c.len_utf8() - c.len_utf16();
                extra.push((start + c.len_utf8(), n));
            }
        }
        Self {
            file,
            first,
            extra,
            prefixes: None,
        }
    }

    fn offset(&self, at: usize) -> usize {
        at - self.extra[self.extra.partition_point(|p| p.0 <= at) - 1].1
    }

    fn ranges(&self, site: Site) -> Vec<[usize; 3]> {
        let mut ranges = Vec::new();
        if let Some(prefix) = self.prefixes.and_then(|p| p.get(&(site.start, site.end))) {
            for &component in prefix {
                self.extend(&mut ranges, component);
            }
        }
        self.extend(&mut ranges, site);
        ranges
    }

    fn extend(&self, ranges: &mut Vec<[usize; 3]>, site: Site) {
        for line in site.first..=site.last {
            let start = self.file.lines[line - 1];
            let end = self
                .file
                .lines
                .get(line)
                .map_or(self.file.text.len(), |n| n - 1);
            let lo = site.start.max(self.first[line - 1]);
            let hi = site
                .end
                .min(end)
                .min(self.file.author.limit(line, start).unwrap_or(end));
            if lo < hi {
                let base = self.offset(start);
                ranges.push([line, self.offset(lo) - base, self.offset(hi) - base]);
            }
        }
    }
}

#[derive(Serialize)]
struct Details {
    pieces: Vec<Vec<[usize; 3]>>,
    items: Vec<Item>,
}

#[derive(Serialize)]
struct Item {
    text: String,
    pieces: Vec<usize>,
    fact: Fact,
}

impl Details {
    fn new(index: &Index<'_>, words: &[Word]) -> Self {
        let mut details = Self {
            pieces: vec![],
            items: vec![],
        };
        let mut used = BTreeMap::new();
        for word in words {
            let pieces = word
                .pieces
                .iter()
                .map(|site| {
                    *used.entry((site.start, site.end)).or_insert_with(|| {
                        details.pieces.push(index.ranges(*site));
                        details.pieces.len()
                    })
                })
                .collect();
            details.items.push(Item {
                text: word.claim.say(),
                pieces,
                fact: word.fact,
            });
        }
        details
    }
}

type Links = BTreeMap<(usize, usize), Vec<(u32, Port, usize)>>;

fn masks(ways: branch::Ways) -> String {
    if ways == 0 {
        String::new()
    } else {
        format!(r#" data-rv-ways="{ways:x}""#)
    }
}

struct Artist<'a> {
    links: &'a Links,
    out: &'a mut String,
    index: &'a Index<'a>,
    fig: &'a Figure,
    serial: usize,
}

impl Artist<'_> {
    fn attributes(&mut self, kind: &str, first: usize, last: usize, words: &[Word]) -> String {
        let details = Details::new(self.index, words);
        let text = xml(&details
            .items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>()
            .join(" "));
        let json = xml(&serde_json::to_string(&details).unwrap());
        let owner = self.fig.body.owner;
        let id = self.serial;
        self.serial += 1;
        let extra = if kind == "fn" { " fn-trigger" } else { "" };
        format!(
            r#"class="tooltip-trigger{extra}" data-rv-id="b{owner}m{id}" data-rv-kind="{kind}" data-rv-body="{owner}" data-rv-line="{first}" data-rv-line-end="{last}" data-rv-details="{json}" data-tooltip-text="{text}""#
        )
    }

    fn label(&self, p: Port) -> String {
        match p {
            Port::Column(s) => self.fig.body.columns[s].label.clone(),
            Port::Function(i) => self.fig.body.calls[&i].0.clone(),
            Port::Build(_, n) => format!("◇{n}"),
            Port::Caller => "caller".into(),
            Port::Literal => "literal".into(),
        }
    }

    fn subject(&self, p: Port) -> String {
        let id = hash(self.fig.body.owner, p);
        let label = xml(&self.label(p));
        if matches!(p, Port::Column(s) if self.fig.body.columns[s].result()) {
            return format!(
                r#"data-rv-var="{id}" data-rv-label="{label}" data-hash="{id}" style="--ink:var(--rv-arrow)""#
            );
        }
        let color = match p {
            Port::Function(i) => {
                let site = self.fig.body.calls[&i].1;
                // For a subscript the first token is the opening bracket.
                let (_, names) = self
                    .links
                    .range((site.start, 0)..=(site.start, site.end))
                    .next()
                    .unwrap();
                names[0].2
            }
            Port::Column(s) => ink(Port::Column(self.fig.body.groups.place(s).slot)),
            _ => ink(p),
        };
        format!(
            r#"data-rv-var="{id}" data-rv-label="{label}" data-hash="{id}" style="--ink:var(--rv-c{color})""#
        )
    }

    fn paint(&mut self) {
        let fig = self.fig;
        // Ink behind the actual targets. Neither shape enlarges a
        // header's box or intercepts an interaction on another mark.
        for &Bracket {
            owner,
            left,
            right,
            end,
        } in &fig.brackets
        {
            let x = left;
            let y = fig.header - 22;
            let color = ink(Port::Column(owner));
            let subject = hash(fig.body.owner, Port::Column(owner));
            write!(self.out,r#"<rect data-rv-family="{subject}" pointer-events="none" x="{x}" y="{y}" width="{}" height="{}" rx="9" fill="var(--rv-c{color})" opacity="0.07"/><path pointer-events="none" d="M {} {} v -5 H {} v 5" stroke="var(--rv-c{color})" stroke-width="1.5" fill="none"/>"#, right-left, end+12-y, left+12, y+11,right-12).unwrap();
        }
        for slot in fig.body.groups.order(fig.body.columns.len()) {
            let column = &fig.body.columns[slot];
            if fig.body.omitted.contains(&slot) {
                continue;
            }
            let x = fig.x[slot];
            let y = fig.header + 5;
            let name = xml(&column.label);
            let who = self.subject(Port::Column(slot));
            let attrs = if column.heading.is_empty() {
                "data-rv-kind=\"temporary\"".into()
            } else {
                self.attributes("header", fig.body.top, fig.body.top, &column.heading)
            };
            let style = if column.result() {
                r#" style="font-style:italic""#
            } else {
                ""
            };
            write!(self.out,r#"<g {attrs} {who}><text class="label" x="{x}" y="{y}" text-anchor="middle"{style}>{name}</text></g>"#).unwrap();
        }
        for s in &fig.lines {
            self.stroke(s);
        }
        for j in &fig.junctions {
            self.junction(j);
        }
        for a in &fig.arrows {
            self.arrow(a);
        }
        for t in &fig.stems {
            self.stem(t);
        }
        for d in &fig.dots {
            self.dot(d);
        }
        for s in &fig.signs {
            self.sign(s);
        }
    }

    fn lane(&self, slot: Slot) -> String {
        if slot == self.fig.body.columns.len() {
            r#"data-rv-control="true" style="--ink:var(--rv-arrow)""#.into()
        } else {
            self.subject(Port::Column(slot))
        }
    }

    fn leg(&mut self, kind: &str, ways: branch::Ways, facts: &[Word]) -> String {
        let b = self.fig.body.branches.as_ref().unwrap();
        let word = &b.legs[&ways].word;
        let token = word.pieces[0];
        let Fact::Way(at, _) = word.fact else {
            unreachable!()
        };
        let words: Vec<_> = std::iter::once(word).chain(facts).cloned().collect();
        let attrs = self.attributes(kind, token.first, token.last, &words);
        format!(r#"{attrs} data-rv-choice="{at}"{}"#, masks(ways))
    }

    fn junction(&mut self, j: &Junction) {
        let (x, b) = (j.x, j.end);
        let upper = j.before.map(|brush| (j.start.expect("upper ring"), brush));
        let who = self.lane(j.slot);
        for l in &j.legs {
            let attrs = self.leg("leg", l.ways, &[]);
            write!(self.out, r#"<g {attrs} {who}>"#).unwrap();
            // The ink itself remains a target up to the ring.
            // In a fan the broadened strip starts three quarters
            // of the way to the knee. Opposite rays can start
            // halfway along as before. Round just the abscissa.
            let (mid, offset) = if j.legs.len() > 2 {
                ((x + 3 * l.x + 2) / 4, 3 * j.shoulder / 4)
            } else {
                (x.midpoint(l.x), j.shoulder / 2)
            };
            if let Some((a, before)) = upper {
                let knee = (l.x, a + j.shoulder);
                self.segment(
                    "",
                    before,
                    false,
                    (x, a),
                    knee,
                    Some([(mid, a + offset), knee]),
                );
            }
            if let Some(after) = l.after {
                let knee = (l.x, b - j.shoulder);
                self.segment(
                    "",
                    after,
                    false,
                    knee,
                    (x, b),
                    Some([knee, (mid, b - offset)]),
                );
            }
            self.out.push_str("</g>");
        }
        let start = j.fork.test.start;
        let ways = masks(j.ways);
        write!(self.out,r#"<g data-rv-kind="fork" {who} data-rv-choice="{start}"{ways} pointer-events="none" stroke="var(--ink)" fill="var(--rv-bg)" stroke-width="2">"#).unwrap();
        if let Some((a, _)) = upper {
            write!(self.out, r#"<circle cx="{x}" cy="{a}" r="5"/>"#).unwrap();
        }
        if j.legs.iter().any(|l| l.after.is_some()) {
            write!(self.out, r#"<circle cx="{x}" cy="{b}" r="5"/>"#).unwrap();
        }
        self.out.push_str("</g>");
    }

    fn stroke(&mut self, s: &Stroke) {
        let who = self.lane(s.slot);
        let attrs = match &s.purpose {
            Purpose::Answer(g) => {
                // An inline edit can take up a whole rail. Its
                // condition is still owed, with its own token.
                let pair;
                let arm = self
                    .fig
                    .body
                    .branches
                    .as_ref()
                    .and_then(|family| family.legs.get(&s.ways))
                    .filter(|_| g.inline.is_some());
                let words = if let Some(arm) = arm {
                    pair = [g.word.clone(), arm.word.clone()];
                    pair.as_slice()
                } else {
                    std::slice::from_ref(&g.word)
                };
                let attrs = self.attributes(
                    "line",
                    if g.inline.is_some() {
                        g.first
                    } else {
                        g.first - 1
                    },
                    g.last,
                    words,
                );
                attrs + &masks(s.ways)
            }
            Purpose::Scope => {
                let (site, word) = self.fig.body.columns[s.slot].scope.as_ref().unwrap();
                let attrs =
                    self.attributes("scope", site.first, site.last, std::slice::from_ref(word));
                attrs + &masks(s.ways)
            }
            Purpose::Connection {
                first, last, words, ..
            } => {
                if self
                    .fig
                    .body
                    .branches
                    .as_ref()
                    .is_some_and(|b| b.legs.contains_key(&s.ways))
                {
                    self.leg("rail", s.ways, words)
                } else {
                    self.attributes("connector", *first, *last, words) + &masks(s.ways)
                }
            }
        };
        self.segment(
            &format!("{attrs} {who} "),
            s.brush,
            matches!(
                s.purpose,
                Purpose::Answer(_) | Purpose::Connection { settled: true, .. }
            ),
            (s.x, s.start),
            (s.x, s.end),
            Some([(s.x, s.start), (s.x, s.end)]),
        );
    }

    fn segment(
        &mut self,
        attrs: &str,
        brush: Brush,
        full: bool,
        (x, a): (usize, usize),
        (y, b): (usize, usize),
        hit: Option<[(usize, usize); 2]>,
    ) {
        let (state, dash) = match brush {
            Brush::Full => ("full_privilege", ""),
            Brush::Double => ("partial_privilege", ""),
            Brush::Hidden => ("hidden", ""),
            Brush::Missing => ("full_privilege_uninit", " stroke-dasharray=\"4 3\""),
            Brush::Waiting => ("result", ""),
            Brush::Control => ("control", ""),
        };
        let stroke = if brush == Brush::Waiting {
            "var(--rv-arrow)"
        } else {
            "var(--ink)"
        };
        let ink = if full || matches!(brush, Brush::Control | Brush::Waiting) {
            format!(r#"data-rv-state="{state}""#)
        } else {
            r#"opacity="0.32""#.into()
        };
        write!(
            self.out,
            r#"<g {attrs}{ink} stroke="{stroke}" fill="none">"#
        )
        .unwrap();
        if let Some([(u, c), (v, d)]) = hit {
            write!(
                self.out,
                r#"<polyline class="hit" stroke-width="13" points="{u},{c} {v},{d}"/>"#
            )
            .unwrap();
        }
        if brush == Brush::Hidden {
            write!(self.out,r#"<polyline stroke-width="4" stroke-linecap="round" stroke-dasharray="0 7" points="{x},{a} {y},{b}"/>"#).unwrap();
        } else if matches!(brush, Brush::Full | Brush::Control | Brush::Waiting) {
            let width = if brush == Brush::Full { 5 } else { 2 };
            let cap = if x == y {
                ""
            } else {
                r#" stroke-linecap="round""#
            };
            write!(
                self.out,
                r#"<polyline stroke-width="{width}"{cap} points="{x},{a} {y},{b}"/>"#
            )
            .unwrap();
        } else {
            for (xx, yy) in [(x - 2, y - 2), (x + 2, y + 2)] {
                // A mere x offset would collapse the two tracks of
                // a shallow slant into a single thick line.
                let path = if x == y {
                    format!("{xx},{a} {yy},{b}")
                } else if (y > x) == (xx < x) {
                    format!("{xx},{a} {xx},{} {yy},{}", a + 2, b + 2)
                } else {
                    format!("{xx},{} {yy},{} {yy},{b}", a - 2, b - 2)
                };
                write!(
                    self.out,
                    r#"<polyline stroke-width="1.6"{dash} points="{path}"/>"#
                )
                .unwrap();
            }
        }
        self.out.push_str("</g>");
    }

    fn dot(&mut self, d: &At<Dot>) {
        let (x, y) = (d.x, d.y);
        let who = self.subject(Port::Column(d.item.slot));
        let attrs = self.attributes("dot", d.row, d.row, &d.item.words) + &masks(d.ways);
        let mut possible = false;
        let drop = if let Some(b) = &self.fig.body.branches {
            let key = d.item.payment();
            b.drops.get(&(d.item.slot, key, d.ways)).map(|&mask| {
                let mixed = d
                    .item
                    .words
                    .iter()
                    .find_map(|word| match &word.claim {
                        Claim::OldCases(b)
                        | Claim::Leaves(_, _, crate::steps::words::Exit::Cases(b)) => {
                            Some(b.empty & mask)
                        }
                        _ => None,
                    })
                    .unwrap_or(0);
                possible = mask != d.ways || mixed != 0;
                let private = if mixed == 0 {
                    String::new()
                } else {
                    format!(r#" data-rv-drop-mixed="{mixed:x}""#)
                };
                let certainty = if possible { "may" } else { "true" };
                format!(r#" data-rv-drop="{certainty}" data-rv-drop-ways="{mask:x}"{private}"#)
            })
        } else {
            d.item
                .drop
                .map(|id| format!(r#" data-rv-drop="true" data-rv-destruction="{id}""#))
        };
        let radius = if possible { 8 } else { 6 };
        let fill = if d.item.after == Some(Brush::Waiting) {
            "var(--rv-arrow)"
        } else {
            "var(--ink)"
        };
        write!(
            self.out,
            r#"<g {attrs} {who}{}><circle cx="{x}" cy="{y}" r="{radius}" fill="{fill}"/>"#,
            drop.as_deref().unwrap_or("")
        )
        .unwrap();
        if possible {
            write!(self.out,r#"<polygon class="possible" fill="none" stroke="var(--rv-drop-notch)" stroke-linejoin="round" stroke-width="2" points="{},{} {},{} {},{}"/>"#,x-4,y-2,x+4,y-2,x,y+4).unwrap();
        } else if drop.is_some() {
            write!(
                self.out,
                r#"<polygon class="notch" points="{},{} {},{} {},{}"/>"#,
                x - 4,
                y - 2,
                x + 4,
                y - 2,
                x,
                y + 4
            )
            .unwrap();
        }
        if d.item.through {
            // Entirely above the arrow and beside the stem. Use
            // strokes so the symbol never depends on font metrics.
            let (cx, cy) = (x + 10, y - 10);
            write!(self.out,r#"<path d="M {cx} {} v 8 M {} {} l 7 4 M {} {} l 7 -4" fill="none" stroke="var(--ink)" stroke-width="2" stroke-linecap="round"/>"#,cy-4,cx-3,cy-2,cx-3,cy+2).unwrap();
        }
        if let Some(name) = &d.item.label {
            self.field_name(None, name, x - 11, y + 4, false);
        }
        self.out.push_str("</g>");
    }

    // Anchor by the endpoint. Centring a conservative estimate of
    // the width would pull long names away from their own marks.
    fn field_name(&mut self, receiving: Option<Slot>, name: &str, x: usize, y: usize, right: bool) {
        let anchor = if right { "start" } else { "end" };
        // The group already carries the sender's ink.
        let color = receiving
            .map(|s| {
                format!(
                    ";--ink:var(--rv-c{})",
                    ink(Port::Column(self.fig.body.groups.place(s).slot))
                )
            })
            .unwrap_or_default();
        write!(self.out,r#"<text class="label" style="font-size:12px;direction:ltr{color}" text-anchor="{anchor}" x="{x}" y="{y}">{}</text>"#,xml(name)).unwrap();
    }

    fn sign(&mut self, s: &At<Sign>) {
        let who = self.subject(s.item.port);
        if let Port::Build(_, n) = s.item.port {
            let attrs = self.attributes("build", s.row, s.row, &s.item.words) + &masks(s.ways);
            let (x, y, r) = (s.x, s.y, radius(s.item.port));
            write!(self.out,r#"<g {attrs} {who}><rect x="{}" y="{}" width="{}" height="28" fill="transparent"/><polygon points="{x},{} {},{y} {x},{} {},{y}" fill="var(--rv-bg)" stroke="var(--ink)" stroke-width="2"/><text class="label" style="font-size:12px" text-anchor="middle" x="{x}" y="{}">{n}</text></g>"#,x-r,y-14,2*r,y-13,x+r-2,y+13,x-r+2,y+4).unwrap();
            return;
        }
        let attrs = self.attributes("fn", s.row, s.row, &s.item.words) + &masks(s.ways);
        write!(self.out,r#"<g {attrs} {who}><rect x="{}" y="{}" width="20" height="26" fill="transparent"/><text class="fn-sign" text-anchor="middle" x="{}" y="{}">ƒ</text></g>"#,s.x-10,s.y-13,s.x,s.y+6).unwrap();
    }

    fn stem(&mut self, t: &At<Stem>) {
        let who = self.subject(t.item.from);
        let attrs = self.attributes("stem", t.row, t.row, std::slice::from_ref(&t.item.word))
            + &masks(t.ways);
        let (x, y) = (t.x, t.y);
        let path = format!("{},{y} {x},{y}", x + 30);
        write!(self.out,r#"<g {attrs} {who}><polyline class="hit" points="{path}" stroke-width="11"/><polyline class="shaft arrow-shaft" points="{path}" stroke-width="2" stroke-dasharray="5 3"/><circle cx="{x}" cy="{y}" r="5" fill="var(--rv-bg)" stroke="var(--rv-arrow)" stroke-width="2"/></g>"#).unwrap();
    }

    fn arrow(&mut self, a: &At<Route>) {
        let arrow = &a.item.arrow;
        let who = self.subject(arrow.from);
        let to = hash(self.fig.body.owner, arrow.to);
        let label = xml(&self.label(arrow.to));
        let attrs = self.attributes("arrow", a.row, a.row, std::slice::from_ref(&arrow.word))
            + &masks(a.ways);
        let loan = arrow.loan();
        let event = match arrow.from {
            _ if matches!(
                arrow.word.fact,
                Fact::Release(_) | Fact::ReleaseAt(..) | Fact::ReleaseOn(..)
            ) =>
            {
                "end_borrow"
            }
            _ if loan.is_some() => "borrow",
            Port::Caller => "init_ref_param",
            _ if matches!(
                arrow.word.claim,
                Claim::SliceRead(..)
                    | Claim::ReferenceResult {
                        form: crate::steps::words::ResultForm::Converted,
                        ..
                    }
            ) =>
            {
                "slice"
            }
            _ if arrow.moved => "move",
            _ => "copy",
        };
        let dash = if loan.is_some() {
            r#" stroke-dasharray="5 3""#
        } else {
            ""
        };
        let exclusive = loan.is_some_and(|a| a.kind != crate::steps::words::BorrowKind::Shared);
        let width = if arrow.moved || exclusive { 4 } else { 2 };
        let points = a.item.points(a.y);
        let path = points
            .iter()
            .map(|(x, y)| format!("{x},{y}"))
            .collect::<Vec<_>>()
            .join(" ");
        let n = points.len();
        let (x, y) = points[n - 1];
        let (u, v) = points[n - 2];
        let angle = ((y as f64) - (v as f64))
            .atan2((x as f64) - (u as f64))
            .to_degrees();
        write!(self.out,r#"<g {attrs} {who} data-rv-to="{to}" data-rv-to-label="{label}" data-rv-event="{event}"><polyline class="hit" points="{path}" stroke-width="11"/><polyline class="shaft arrow-shaft" points="{path}" stroke-width="{width}"{dash}/><polygon class="arrow-head" points="0,0 -9,-5 -9,5" transform="translate({x} {y}) rotate({angle:.3})"/>"#).unwrap();
        let (start, end) = (a.item.start, a.item.end);
        // Above a rightward arrow the sender's star can reach
        // fifteen pixels past the axis. Leave three more before text.
        let offset = if start < end { 18 } else { 11 };
        for ((port, origin, toward, margin), label) in
            [(arrow.from, start, end, offset), (arrow.to, end, start, 21)]
                .into_iter()
                .zip(&arrow.fields)
        {
            let (Port::Column(slot), Some(name)) = (port, label) else {
                continue;
            };
            if origin == toward {
                self.field_name(None, name, origin - 42, a.y + 4, false);
            } else {
                let right = origin < toward;
                let x = if right {
                    origin + margin
                } else {
                    origin - margin
                };
                self.field_name((port == arrow.to).then_some(slot), name, x, a.y - 7, right);
            }
        }
        self.out.push_str("</g>");
    }
}
