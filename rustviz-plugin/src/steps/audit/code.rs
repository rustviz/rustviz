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

#[derive(Default)]
pub(super) struct Grid {
    rows: Vec<Row>,
    // Heights with a checked access through a reference.
    pub stars: BTreeSet<Px>,
    // A statement break has no track in its interior.
    pub inline: BTreeSet<(Px, Px)>,
    // Leave 16 px after the two endpoint dots on a column.
    pub pairs: BTreeSet<(Px, Px)>,
    // Boundaries in the complete lexical scan, before colouring.
    // Used to check a link to the end of a right operand.
    edges: Vec<u32>,
    // Full visible tokens recovered from the code SVG and file.
    controls: BTreeMap<usize, Site>,
    // Token starts indexing the full, checked source panel.
    words: BTreeMap<usize, usize>,
    pub paired_returns: BTreeSet<usize>,
    // Heights where the next or previous gap contains a slope.
    pub slope_below: BTreeSet<Px>,
    pub slope_above: BTreeSet<Px>,
    pub call_colors: BTreeMap<usize, usize>,
    selectors: BTreeMap<(usize, usize), Vec<Site>>,
}

impl Grid {
    pub fn control(&self, file: &Listing, start: usize, end: usize, word: &str) -> Result<Site> {
        ensure!(start < end, "missing {word} interval");
        let mut tokens = self.controls.range(start..end);
        let (_, &site) = tokens.next().context("missing control token")?;
        ensure!(
            site.end <= end && tokens.next().is_none() && fragment(file, site) == Some(word),
            "expected one complete {word} token"
        );
        Ok(site)
    }

    pub fn ending(&self, rhs: Site) -> Result<Site> {
        let end = u32::try_from(rhs.end)?;
        let [.., start, stop] = &self.edges[..self.edges.partition_point(|&b| b <= end)] else {
            bail!("missing last token")
        };
        let start = *start as usize;
        let row = self.rows.get(rhs.last - 1).context("missing final line")?;
        ensure!(
            *stop == end && start >= rhs.start && row.start < rhs.end && rhs.end <= row.end,
            "right operand ends inside a token or outside its row"
        );
        Ok(Site {
            first: rhs.last,
            start: start.max(row.start),
            ..rhs
        })
    }

    pub fn new(file: &Listing) -> Self {
        let rows = file
            .text
            .split('\n')
            .enumerate()
            .map(|(i, raw)| {
                let start = file.lines[i];
                let end = file.author.limit(i + 1, start).unwrap_or(start + raw.len());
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
        let mut edges = vec![at as u32];
        for t in tokenize(&file.text[at..], FrontmatterAllowed::Yes) {
            let end = at + t.len as usize;
            edges.push(end as u32);
            if t.kind == K::Ident && matches!(&file.text[at..end], "if" | "match" | "else") {
                controls.insert(at, file.range(at, end).expect("whole token"));
            }
            at = end;
        }
        Self {
            rows,
            edges,
            stars: BTreeSet::new(),
            inline: BTreeSet::new(),
            pairs: BTreeSet::new(),
            controls,
            words: BTreeMap::new(),
            paired_returns: BTreeSet::new(),
            slope_below: BTreeSet::new(),
            slope_above: BTreeSet::new(),
            call_colors: BTreeMap::new(),
            selectors: BTreeMap::new(),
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
        for &(a, b) in &self.inline {
            let row = &self.rows[self.row(a) - 1];
            ensure!(
                row.tracks.range(a..=b).count() == 2,
                "intervening track at inline edit"
            );
        }
        for (i, r) in self.rows.iter().enumerate() {
            if r.count == 0 {
                ensure!(r.tracks.is_empty(), "track on hidden row");
                continue;
            }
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
                    let floor = if self.paired_returns.contains(&(i + 1))
                        || self.slope_below.contains(&at)
                        || self.slope_above.contains(&y)
                    {
                        36
                    } else if self.stars.contains(&y) || self.pairs.contains(&(at, y)) {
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
        let links = self
            .selectors
            .get(&(s.start, s.end))
            .map_or(std::slice::from_ref(&s), Vec::as_slice);
        for &s in links {
            let before = parts.len();
            for (i, row) in self.rows[s.first - 1..s.last].iter().enumerate() {
                let start = s.start.max(row.content);
                let end = s.end.min(row.end);
                if start < end {
                    parts.push([s.first + i, row.units(start), row.units(end)]);
                }
            }
            ensure!(before < parts.len(), "empty link");
        }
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

fn read_text<'a>(
    parts: impl Iterator<Item = Element<'a>>,
    n: usize,
    spans: &mut Spans<'a>,
) -> Result<String> {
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
    Ok(s)
}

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
    let s = read_text(parts, n, spans)?;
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
    subjects: BTreeSet<usize>,
    selectors: BTreeMap<(usize, usize), Vec<Site>>,
    by_start: BTreeMap<usize, Vec<(u32, Subject, usize)>>,
}

impl Links {
    fn gather(file: &Listing, bodies: &[Member<'_>], grid: &mut Grid) -> Result<Self> {
        type Colors = BTreeMap<usize, usize>;
        let gather = |m: &Member<'_>, mut links: Self, mut colors: Colors| {
            let mut add = |at: usize, subject: Subject| {
                if matches!(subject,Subject::Slot(s) if m.contracts[0].omitted.contains(&s)) {
                    return;
                }
                let color = match subject {
                    Subject::Slot(s) => Subject::Slot(m.places.place(s).slot).color(),
                    _ => subject.color(),
                };
                let list = links.by_start.entry(at).or_default();
                if m.visits.len() == 1 || list.last() != Some(&(m.owner, subject, color)) {
                    list.push((m.owner, subject, color));
                }
            };
            for (i, b) in m.f.bindings.iter().enumerate() {
                if b.subject.is_some() {
                    links.subjects.insert(b.token.start);
                }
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
                        let history::Input::From(id) = *arg else {
                            bail!("missing formatting address")
                        };
                        let lit = shape.template.context("missing format string")?;
                        let source = match &h.events[id].action {
                            history::Action::Borrow { source, .. } => source,
                            history::Action::Read {
                                source,
                                mode: history::Mode::Share,
                                field: Some(field),
                                ..
                            } if source.token.start >= lit.end
                                && field.token.start > source.token.end =>
                            {
                                source
                            }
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
                        Write { target, .. }
                        | Store {
                            target,
                            field: None,
                            ..
                        } if target.token != m.f.bindings[target.slot].token => {
                            add(target.token.start, Subject::Slot(target.slot))
                        }
                        Read {
                            mode: history::Mode::Update,
                            ..
                        }
                        | Load { implicit: true, .. } => {}
                        Borrow { source, .. }
                            if captures.contains(&id) || source.slot >= m.f.bindings.len() => {}
                        _ if e.action.occurrence().is_some() => {
                            let (source, field) = e.action.occurrence().unwrap();
                            add(source.token.start, Subject::Slot(source.slot));
                            if source.receiver.is_some() {
                                continue;
                            }
                            if !field.prefix.is_empty() {
                                let key = (field.token.start, field.token.end);
                                let selectors = field.tokens().collect::<Vec<_>>();
                                ensure!(
                                    links
                                        .selectors
                                        .entry(key)
                                        .or_insert_with(|| selectors.clone())
                                        == &selectors,
                                    "conflicting paths"
                                );
                            }
                            let col = m.places.column(source.subject(Some(field)));
                            for token in field.tokens() {
                                add(token.start, Subject::Slot(col))
                            }
                        }
                        Read { source, .. }
                        | Borrow { source, .. }
                        | Mention { source, .. }
                        | Load { source, .. } => {
                            add(source.token.start, Subject::Slot(source.slot))
                        }
                        Call { path, .. } if c.calls.contains_key(&id) => {
                            let id = if m.visits.len() == 1 { id } else { path.start };
                            colors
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
                            for token in tokenize(raw, FrontmatterAllowed::No) {
                                if matches!(token.kind, K::Ident | K::RawIdent) {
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
            Ok((links, colors))
        };
        let mut links = Self::default();
        let mut colors = Colors::new();
        for m in bodies {
            (links, colors) = drawing::one(m.owner, || gather(m, links, colors))?;
        }
        grid.call_colors = colors;
        grid.selectors = std::mem::take(&mut links.selectors);
        Ok(links)
    }
}
fn tokens(file: &Listing, grid: &mut Grid, mut links: Links, mut spans: Spans<'_>) -> Result<()> {
    let mut offset = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
    let mut row = 0;
    for token in crate::steps::file::selector_tokens(&file.text[offset..], FrontmatterAllowed::Yes)
    {
        let end = offset + token.len as usize;
        let raw = &file.text[offset..end];
        let subjects = links.by_start.remove(&offset);
        let class = match token.kind {
            K::And if subjects.is_some() => {
                ensure!(
                    links.subjects.contains(&offset)
                        && subjects
                            .as_ref()
                            .unwrap()
                            .iter()
                            .all(|entry| matches!(entry.1, Subject::Slot(_))),
                    "ampersand without a subject"
                );
                "var"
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
            if offset >= at.end {
                ensure!(subjects.is_none(), "link outside the listing");
                offset += piece.len();
                continue;
            }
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
                        .map(|&(owner, p, _)| p.key(owner))
                        .collect::<Vec<_>>()
                        .join(" ");
                    tag.expect("style", ink(names[0].2))?;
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

fn read_omission(
    file: &Listing,
    node: Element<'_>,
    first: usize,
    last: usize,
    digits: usize,
) -> Result<(Px, String)> {
    let mut tag = Tag::open(node, "text")?;
    tag.expect("class", "code")?;
    tag.expect("data-rv-kind", "omission")?;
    tag.expect("x", (12 + 9 * (digits + 3)).to_string())?;
    tag.expect("style", "fill:var(--rv-comment)")?;
    let y = tag.coord("y")?;
    tag.finish()?;
    let range = if first == last {
        format!("Line {first}")
    } else {
        format!("Lines {first} to {last}")
    };
    let mut spans = Spans::new();
    let actual = read_text(node.children(), first, &mut spans)?;
    let mut expected = format!("{range} not shown: ");
    let mut units = expected.len();
    let mut names = 0;
    for row in first..=last {
        if let crate::steps::author::Cut::Hidden(Some(site)) = file.author.cuts[&row] {
            if names > 0 {
                expected.push_str(", ");
                units += 2;
            }
            let name = file.snippet(site);
            if !name.is_ascii() {
                let span = spans
                    .remove(&(first, units + 1))
                    .context("missing name isolate")?;
                Tag::open(span, "tspan")?.finish()?;
                ensure!(text(span)? == name, "split helper name");
            }
            expected.push_str(&format!("`{name}`"));
            units += name.encode_utf16().count() + 2;
            names += 1;
        }
    }
    expected.push('.');
    ensure!(
        names > 0 && spans.is_empty() && actual == expected,
        "wrong omission"
    );
    Ok((y - 5, actual))
}

pub(super) fn inspect(
    file: &Listing,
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
    let mut spans = Spans::new();
    let digits = file.lines.len().to_string().len();
    let mut expected_width = 160;
    let mut previous: Option<&Row> = None;
    let mut previous_fork = false;
    let mut omitted_through = 0;
    for (i, row) in grid.rows.iter_mut().enumerate() {
        let n = i + 1;
        let hidden = file.author.hidden(n);
        ensure!(!hidden || !headers.contains(&n), "heading on hidden row");
        if n <= omitted_through {
            // No baseline. Searches by height still find the marker.
            row.last = previous.context("missing omission")?.last;
            row.first = row.last + 1;
            continue;
        }
        let start = row.start;
        let line = elements.next().context("missing code line")?;
        let message;
        let (center, spread, raw) = if hidden {
            omitted_through = (n..=file.lines.len())
                .take_while(|&k| file.author.hidden(k))
                .last()
                .unwrap();
            // Leave count at zero. Even the marker has no track.
            let (center, caption) = read_omission(file, line, n, omitted_through, digits)?;
            message = caption;
            (center, 0, message.as_str())
        } else {
            let raw = &file.text[start..row.end];
            let (center, tracks, spread) = read_line(line, n, digits, &mut spans, raw)?;
            // Every advertised track must be occupied (see complete).
            ensure!(
                (1..=height / 22 + 1).contains(&tracks)
                    && spread % 2 == 0
                    && (22 * (tracks - 1)..=36 * (tracks - 1)).contains(&spread),
                "invalid track count or extent"
            );
            row.count = tracks;
            (center, spread, raw)
        };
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
            let pitch = if previous_fork || ends.contains(&(i + 1)) {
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
        if !hidden && !raw.is_ascii() {
            let mut units = 0;
            for (byte, c) in raw.char_indices() {
                units += c.len_utf16();
                if !c.is_ascii() {
                    row.offsets.push((start + byte + c.len_utf8(), units));
                }
            }
        }
        previous_fork = ends.contains(&(i + 1));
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
