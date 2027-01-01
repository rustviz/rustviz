//! Read the source as text first. Index the actual token spans
//! by their start in the browser. Check the boundaries of each styled
//! or non-ASCII token against the compiler's file.
use super::*;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use unicode_width::UnicodeWidthStr;

struct Row {
    start: usize,
    content: usize,
    end: usize,
    first: Px,
    last: Px,
    // Absolute byte position and UTF-16 column after a wide token.
    offsets: Vec<(usize, usize)>,
    tracks: BTreeMap<Px, (Px, Px)>,
    count: Px,
}

impl Row {
    fn units(&self, byte: usize) -> usize {
        let i = self.offsets.partition_point(|&(end, _)| end <= byte);
        if i == 0 {
            return byte - self.start;
        }
        let (pos, units) = self.offsets[i - 1];
        units + (byte - pos)
    }
}

pub(super) struct Grid {
    rows: Vec<Row>,
    // Full visible tokens recovered from the code SVG and file.
    controls: BTreeMap<usize, Site>,
    // Token starts indexing the full, checked source panel.
    words: BTreeMap<usize, usize>,
    // Two measured dots on a column still awaiting its semicolon.
    pub scope_pairs: BTreeSet<(Px, Px)>,
    pub fixed_pitch: BTreeSet<usize>,
    pub call_colors: BTreeMap<usize, usize>,
}

impl Grid {
    pub fn control(&self, file: &File, start: usize, end: usize, word: &str) -> Result<Site> {
        ensure!(start < end, "missing {word} interval");
        let mut tokens = self.controls.range(start..end);
        let (_, &site) = tokens.next().context("missing control token")?;
        ensure!(
            site.end <= end && tokens.next().is_none() && fragment(file, site) == Some(word),
            "expected one complete {word} token"
        );
        Ok(site)
    }

    pub fn new(file: &File) -> Self {
        let rows = file
            .text
            .split('\n')
            .enumerate()
            .map(|(i, raw)| {
                let start = file.lines[i];
                let end = file
                    .author
                    .ends
                    .get(&(i + 1))
                    .copied()
                    .unwrap_or(start + raw.len());
                Row {
                    start,
                    end,
                    content: end,
                    first: 0,
                    last: 0,
                    offsets: vec![],
                    tracks: BTreeMap::new(),
                    count: 0,
                }
            })
            .collect();
        // Contracts can need a keyword before the list of names
        // still requiring colour is known. Index complete lexical
        // tokens first. The panel must reproduce each of them.
        let mut controls = BTreeMap::new();
        let mut at = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
        for t in tokenize(&file.text[at..], FrontmatterAllowed::Yes) {
            let end = at + t.len as usize;
            if t.kind == K::Ident && matches!(&file.text[at..end], "if" | "match" | "else") {
                controls.insert(at, file.range(at, end).expect("whole token"));
            }
            at = end;
        }
        Self {
            rows,
            controls,
            words: BTreeMap::new(),
            scope_pairs: BTreeSet::new(),
            fixed_pitch: BTreeSet::new(),
            call_colors: BTreeMap::new(),
        }
    }

    pub fn first(&self, row: usize) -> Px {
        self.rows[row - 1].first
    }
    pub fn last(&self, row: usize) -> Px {
        self.rows[row - 1].last
    }

    pub fn words(&self, body: Site) -> impl Iterator<Item = usize> + '_ {
        self.words.range(body.start..body.end).map(|(_, &row)| row)
    }

    pub fn row(&self, y: Px) -> usize {
        self.rows.partition_point(|r| r.last < y) + 1
    }

    pub fn use_track(&mut self, row: usize, y: Px, up: Px, down: Px) -> Result<()> {
        let r = &mut self.rows[row - 1];
        ensure!(
            (r.first..=r.last).contains(&y),
            "off track at {y} on row {row}"
        );
        let (top, bottom) = r.tracks.entry(y).or_insert((y, y));
        *top = (*top).min(y - up);
        *bottom = (*bottom).max(y + down);
        Ok(())
    }

    pub fn complete(&self) -> Result<()> {
        for (i, r) in self.rows.iter().enumerate() {
            ensure!(
                r.count == r.tracks.len().max(1) as Px
                    && r.tracks.keys().next().is_none_or(|&p| p == r.first)
                    && r.tracks.keys().next_back().is_none_or(|&p| p == r.last),
                "unused track on row {}",
                i + 1
            );
            let mut last = None;
            for (&y, &(top, bottom)) in &r.tracks {
                if let Some((at, end)) = last {
                    let step: Px = y - at;
                    // The rectangles are disjoint, and moving the lower
                    // track two pixels up must violate a constraint.
                    let floor = if self.fixed_pitch.contains(&(i + 1)) {
                        36
                    } else if self.scope_pairs.contains(&(at, y)) {
                        12 + 16
                    } else {
                        22
                    };
                    ensure!(
                        top > end
                            && step >= floor
                            && step % 2 == 0
                            && (step == floor || top - 2 <= end),
                        "unsafe or excess room on line {}",
                        i + 1
                    );
                }
                last = Some((y, bottom));
            }
        }
        Ok(())
    }

    pub fn ranges(&self, s: Site) -> Result<Vec<[usize; 3]>> {
        let mut parts = vec![];
        for (i, row) in self.rows[s.first - 1..s.last].iter().enumerate() {
            let start = s.start.max(row.content);
            let end = s.end.min(row.end);
            if start < end {
                parts.push([s.first + i, row.units(start), row.units(end)]);
            }
        }
        ensure!(!parts.is_empty(), "empty link");
        Ok(parts)
    }
}

pub(super) fn visible_text(raw: &str) -> impl Iterator<Item = char> + '_ {
    raw.chars().map(|c| match c {
        '\u{fffe}' | '\u{ffff}' => '\u{fffd}',
        c if c < ' ' && !matches!(c, '\t' | '\r' | '\n') => {
            char::from_u32(c as u32 + 0x2400).unwrap()
        }
        c => c,
    })
}

type Spans<'a> = BTreeMap<(usize, usize), Element<'a>>;

fn read_line<'a>(
    node: Element<'a>,
    n: usize,
    digits: usize,
    spans: &mut Spans<'a>,
    raw: &str,
) -> Result<(Px, Px, Px)> {
    let mut tag = Tag::open(node, "text")?;
    tag.expect("class", "code")?;
    tag.expect("x", "12")?;
    tag.expect("data-rv-id", format!("code:L{n}"))?;
    tag.expect("data-rv-kind", "code_line")?;
    tag.expect("data-rv-line", n.to_string())?;
    let y = tag.coord("y")?;
    let tracks = tag.coord("data-rv-tracks")?;
    let span = if tracks > 1 {
        tag.coord("data-rv-spread")?
    } else {
        0
    };
    tag.finish()?;

    let mut parts = node.children();
    let space = parts.next().context("missing indentation")?;
    ensure!(space.is_text() && space.text() == Some(" "), "indentation");
    let gutter = parts.next().context("missing number")?;
    let mut num = Tag::open(gutter, "tspan")?;
    num.expect("class", "line-number")?;
    num.finish()?;
    ensure!(text(gutter)? == format!("{n:>digits$}  "), "line number");
    let mut s = String::new();
    let mut column = 0;
    for part in parts {
        let body = if part.is_text() {
            part.text().context("source text")?
        } else {
            ensure!(spans.insert((n, column), part).is_none(), "repeated span");
            text(part)?
        };
        s.push_str(body);
        column += body.encode_utf16().count();
    }
    ensure!(
        s.chars().eq(visible_text(raw)),
        "source changed on line {n}"
    );
    Ok((y - 5, tracks, span))
}

// Resolve each individual identifier, including every component of
// a path. A single spelling can have several module instantiations.
#[derive(Default)]
struct Links {
    by_start: BTreeMap<usize, Vec<(u32, Subject)>>,
}

impl Links {
    fn gather(file: &File, bodies: &[Member<'_>], grid: &mut Grid) -> Result<Self> {
        let mut links = Self::default();
        for m in bodies {
            let mut add = |at: usize, subject: Subject| {
                if matches!(subject,Subject::Slot(s) if m.contracts[0].omitted.contains(&s)) {
                    return;
                }
                let list = links.by_start.entry(at).or_default();
                if m.visits.len() == 1 || list.last() != Some(&(m.owner, subject)) {
                    list.push((m.owner, subject));
                }
            };
            for (i, b) in m.f.bindings.iter().enumerate() {
                add(b.token.start, Subject::Slot(i));
            }
            // Establish independently which operands are *inside*
            // the literal. Keep their exact underline ranges, but do
            // not expect an identifier span in a string token.
            for (h, c) in m.visits.iter().zip(&m.contracts) {
                let mut captures = BTreeSet::new();
                for e in h.events {
                    let history::Action::Call {
                        format: Some(shape),
                        args,
                        ..
                    } = &e.action
                    else {
                        continue;
                    };
                    for arg in args {
                        let lit = shape.template.context("missing format string")?;
                        let id = match *arg {
                            history::Input::Computed(i) => {
                                ensure!(
                                    matches!(&h.events[i].action,history::Action::Compute{site,result,..}
                                if site.start>=lit.end && scalar(result)),
                                    "invalid calculated field"
                                );
                                continue;
                            }
                            history::Input::From(id) => id,
                            history::Input::Constant => bail!("missing formatting address"),
                        };
                        let source = match &h.events[id].action {
                            history::Action::Lend { site, .. } if site.start >= lit.end => continue,
                            history::Action::Borrow { source, .. } => source,
                            history::Action::Call {
                                path,
                                format: None,
                                result,
                                ..
                            } if path.start >= lit.end && scalar(result) => continue,
                            _ => bail!("format operand"),
                        };
                        if source.token.start < lit.end {
                            ensure!(
                                source.token.start >= lit.start
                                    && source.token.end <= lit.end
                                    && captures.insert(id),
                                "capture range"
                            );
                        }
                    }
                }
                for (id, e) in h.events.iter().enumerate() {
                    use history::Action::*;
                    match e.action {
                        Write { target, .. } | Store { target, .. }
                            if target.token != m.f.bindings[target.slot].token =>
                        {
                            add(target.token.start, Subject::Slot(target.slot))
                        }
                        Read {
                            mode: history::Mode::Update,
                            ..
                        }
                        | Load { implicit: true, .. } => {}
                        Borrow { source, .. }
                            if captures.contains(&id) || source.slot >= m.f.bindings.len() => {}
                        Read { source, .. }
                        | Borrow { source, .. }
                        | Mention { source, .. }
                        | Load { source, .. } => {
                            add(source.token.start, Subject::Slot(source.slot))
                        }
                        Call { path, .. } if c.calls.contains_key(&id) => {
                            let id = if m.visits.len() == 1 { id } else { path.start };
                            grid.call_colors
                                .entry(path.start)
                                .or_insert(Subject::Call(id).color());
                            let raw = fragment(file, path).context("call name")?;
                            if raw.starts_with('[') {
                                ensure!(raw.ends_with(']'), "unclosed subscript");
                                add(path.start, Subject::Call(id));
                                add(path.end - 1, Subject::Call(id));
                                continue;
                            }
                            let mut at = path.start;
                            let mut count = 0;
                            let operator =
                                matches!(raw, "==" | "!=" | "<" | ">" | "<=" | ">=" | "+" | "+=");
                            for token in tokenize(raw, FrontmatterAllowed::No) {
                                if operator || matches!(token.kind, K::Ident | K::RawIdent) {
                                    add(at, Subject::Call(id));
                                    count += 1;
                                }
                                at += token.len as usize;
                            }
                            ensure!(count > 0, "no callable identifier");
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(links)
    }
}
fn tokens(file: &File, grid: &mut Grid, mut links: Links, mut spans: Spans<'_>) -> Result<()> {
    let mut offset = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
    let mut row = 0;
    for token in tokenize(&file.text[offset..], FrontmatterAllowed::Yes) {
        let end = offset + token.len as usize;
        let raw = &file.text[offset..end];
        if offset == grid.rows[row].end && matches!(token.kind, K::LineComment { doc_style: None })
        {
            offset = end;
            continue;
        }
        let subjects = links.by_start.remove(&offset);
        let class = match token.kind {
            K::Eq | K::Bang | K::Lt | K::Gt | K::Plus
                if subjects
                    .as_ref()
                    .is_some_and(|v| v.iter().all(|(_, s)| matches!(s, Subject::Call(_)))) =>
            {
                "fn"
            }
            K::OpenBracket | K::CloseBracket if subjects.is_some() => {
                ensure!(
                    matches!(subjects.as_ref().unwrap()[0].1, Subject::Call(_)),
                    "bracket without call"
                );
                "fn"
            }
            K::Ident | K::RawIdent if subjects.is_some() => {
                if matches!(subjects.as_ref().unwrap()[0].1, Subject::Call(_)) {
                    "fn"
                } else {
                    "var"
                }
            }
            K::Ident if super::super::style::keyword(raw) => "kw",
            K::LineComment { .. } | K::BlockComment { .. } => "comment",
            K::Literal { .. } => "string",
            _ => "",
        };
        ensure!(
            subjects.is_none() || matches!(class, "var" | "fn"),
            "link on a non-name"
        );
        if matches!(token.kind, K::Ident | K::RawIdent | K::Literal { .. }) && raw != "else" {
            grid.words.insert(offset, row + 1);
        }
        if let Some(s) = grid.controls.get(&offset) {
            ensure!(
                class == "kw" && s.end == end && s.first == row + 1,
                "wrong control token"
            );
        }
        for (part, piece) in raw.split('\n').enumerate() {
            if part > 0 {
                row += 1;
                offset += 1;
            }
            let at = &mut grid.rows[row];
            if token.kind != K::Whitespace && !piece.is_empty() {
                at.content = at.content.min(offset);
            }
            let needs_span = !class.is_empty() || !piece.is_ascii();
            if !piece.is_empty() && needs_span {
                let node = spans
                    .remove(&(row + 1, at.units(offset)))
                    .context("missing span")?;
                let mut tag = Tag::open(node, "tspan")?;
                if !class.is_empty() {
                    tag.expect("class", class)?;
                }
                ensure!(
                    text(node)?.chars().eq(visible_text(piece)),
                    "span boundaries"
                );
                if let Some(names) = &subjects {
                    let keys = names
                        .iter()
                        .map(|&(owner, p)| p.key(owner))
                        .collect::<Vec<_>>()
                        .join(" ");
                    tag.expect("style", ink(names[0].1.color()))?;
                    if class == "fn" {
                        tag.expect("hash", keys)?;
                        tag.expect("data-hash", "0")?;
                    } else {
                        tag.expect("data-hash", keys)?;
                    }
                }
                tag.finish()?;
            } else {
                ensure!(subjects.is_none(), "missing linked name");
            }
            offset += piece.len();
        }
    }
    ensure!(
        links.by_start.is_empty() && spans.is_empty(),
        "unmatched link or extra span"
    );
    Ok(())
}

pub(super) fn inspect(
    file: &File,
    doc: &Document<'_>,
    bodies: &[Member<'_>],
    grid: &mut Grid,
    height: Px,
) -> Result<()> {
    let (width, mut roots) = xml::panel(doc, "code", height)?;
    let group = roots.next().context("missing code")?;
    ensure!(roots.next().is_none(), "extra source layer");
    let mut tag = Tag::open(group, "g")?;
    tag.expect("id", "code")?;
    tag.finish()?;
    let mut elements = group.children();
    let headers: BTreeSet<_> = bodies
        .iter()
        .filter(|m| m.contracts[0].omitted.len() < m.contracts[0].columns.len())
        .map(|m| m.top)
        .collect();
    let ends: BTreeSet<_> = bodies
        .iter()
        .flat_map(|m| &m.visits)
        .flat_map(|h| &h.turns)
        .flat_map(|t| [t.fork.test.last, t.fork.join])
        .collect();
    grid.fixed_pitch.extend(&ends);
    let mut spans = Spans::new();
    let digits = file.lines.len().to_string().len();
    let mut expected_width = 160;
    let mut previous: Option<&Row> = None;
    for (i, row) in grid.rows.iter_mut().enumerate() {
        let start = row.start;
        let raw = &file.text[start..row.end];
        let line = elements.next().context("missing code line")?;
        let (center, tracks, spread) = read_line(line, i + 1, digits, &mut spans, raw)?;
        // Every advertised track must be occupied (see complete).
        ensure!(
            (1..=height / 22 + 1).contains(&tracks)
                && spread % 2 == 0
                && (22 * (tracks - 1)..=36 * (tracks - 1)).contains(&spread),
            "invalid track count or extent"
        );
        row.count = tracks;
        let half = spread / 2;
        row.first = center - half;
        row.last = center + half;
        let header = if headers.contains(&(i + 1)) { 36 } else { 0 };
        if let Some(above) = previous {
            let mid = (above.first + above.last) / 2;
            // Both extremes must be nearer to their own text.
            ensure!(
                mid + center >= 2 * above.last + 18 && mid + center <= 2 * row.first - 18,
                "ambiguous source row"
            );
            let room = row.first - above.last;
            let pitch = if ends.contains(&i) || ends.contains(&(i + 1)) {
                54
            } else {
                36
            };
            ensure!(room >= pitch + header, "overlapping rows");
            ensure!(
                room == pitch + header
                    || mid + center == 2 * above.last + 18
                    || mid + center == 2 * row.first - 18,
                "unused space between rows"
            );
        } else {
            ensure!(row.first == 28 + header, "first baseline");
        }
        expected_width = expected_width.max(
            32 + 9 * (digits + 3 + raw.width() + 4 * raw.bytes().filter(|&b| b == b'\t').count()),
        );
        if !raw.is_ascii() {
            let mut units = 0;
            for (byte, c) in raw.char_indices() {
                units += c.len_utf16();
                if !c.is_ascii() {
                    row.offsets.push((start + byte + c.len_utf8(), units));
                }
            }
        }
        previous = Some(row);
    }
    if let Some(p) = previous {
        ensure!(p.last == height - 30, "last baseline");
    } else {
        ensure!(height == 50, "empty page height");
    }
    ensure!(
        elements.next().is_none() && expected_width as Px == width,
        "extra row or wrong width"
    );
    let links = Links::gather(file, bodies, grid)?;
    tokens(file, grid, links, spans)
}
