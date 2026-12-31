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
    visible: usize,
    first: Px,
    last: Px,
    // Absolute byte position and UTF-16 column after a wide token.
    offsets: Vec<(usize, usize)>,
    tracks: BTreeSet<Px>,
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
    pub call_colors: BTreeMap<usize, usize>,
}

impl Grid {
    pub fn control(&self, file: &File, start: usize, end: usize, word: &str) -> Result<Site> {
        ensure!(start < end, "missing {word} interval");
        let mut tokens = self.controls.range(start..end);
        let (_, &site) = tokens.next().context("missing control token")?;
        ensure!(
            site.end <= end && tokens.next().is_none() && file.snippet(site) == word,
            "expected one complete {word} token"
        );
        Ok(site)
    }

    pub fn visible(&self, row: usize) -> usize {
        self.rows[row - 1].visible
    }
    pub fn first(&self, row: usize) -> Px {
        self.rows[row - 1].first
    }
    pub fn last(&self, row: usize) -> Px {
        self.rows[row - 1].last
    }

    pub fn use_track(&mut self, row: usize, y: Px) -> Result<()> {
        let r = &mut self.rows[row - 1];
        ensure!(
            r.visible > 0 && (r.first..=r.last).contains(&y) && (y - r.first) % 36 == 0,
            "off track at {y} on row {row}"
        );
        r.tracks.insert(y);
        Ok(())
    }

    pub fn complete(&self) -> Result<()> {
        for r in self.rows.iter().filter(|r| r.visible != 0) {
            ensure!(
                r.last - r.first == 36 * (r.tracks.len().max(1) as Px - 1),
                "unused track on row {}",
                r.visible
            );
        }
        Ok(())
    }

    pub fn ranges(&self, s: Site) -> Result<Vec<[usize; 3]>> {
        let mut parts = vec![];
        for row in &self.rows[s.first - 1..s.last] {
            let start = s.start.max(row.content);
            let end = s.end.min(row.end);
            if start < end {
                ensure!(row.visible > 0, "link into a hidden row");
                parts.push([row.visible, row.units(start), row.units(end)]);
            }
        }
        ensure!(!parts.is_empty(), "empty link");
        Ok(parts)
    }
}

fn visible_text(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            '\u{fffe}' | '\u{ffff}' => '\u{fffd}',
            c if c < ' ' && !matches!(c, '\t' | '\r' | '\n') => {
                char::from_u32(c as u32 + 0x2400).unwrap()
            }
            c => c,
        })
        .collect()
}

type Spans<'a> = BTreeMap<(usize, usize), Element<'a>>;

fn read_line<'a>(
    node: Element<'a>,
    n: usize,
    digits: usize,
    spans: &mut Spans<'a>,
    raw: &str,
) -> Result<(Px, Px)> {
    let mut tag = Tag::open(node, "text")?;
    tag.expect("class", "code")?;
    tag.expect("x", "12")?;
    tag.expect("data-rv-id", format!("code:L{n}"))?;
    tag.expect("data-rv-kind", "code_line")?;
    tag.expect("data-rv-line", n.to_string())?;
    let y = tag.coord("y")?;
    let tracks = tag.coord("data-rv-tracks")?;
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
    ensure!(s == visible_text(raw), "source changed on line {n}");
    Ok((y - 5, tracks))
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
                let list = links.by_start.entry(at).or_default();
                if m.visits.len() == 1 || list.last() != Some(&(m.owner, subject)) {
                    list.push((m.owner, subject));
                }
            };
            if let Some((program, _)) = m.iteration {
                for (i, b) in program.names.iter().enumerate() {
                    add(b.token.start, Subject::Slot(i));
                }
                add(program.syntax.test.start, Subject::Slot(0));
                for action in &program.syntax.actions {
                    add(action.variable.start, Subject::Slot(1));
                    let id = action.helper.start;
                    let call = Subject::Call(id);
                    grid.call_colors.entry(id).or_insert(call.color());
                    let mut at = id;
                    for token in tokenize(file.snippet(action.helper), FrontmatterAllowed::No) {
                        if matches!(token.kind, K::Ident | K::RawIdent) {
                            add(at, call);
                        }
                        at += token.len as usize;
                    }
                }
                continue;
            }
            for (i, b) in m.f.bindings.iter().enumerate() {
                add(b.token.start, Subject::Slot(i));
            }
            // Establish independently which operands are *inside*
            // the literal. Keep their exact underline ranges, but do
            // not expect an identifier span in a string token.
            for h in &m.visits {
                let mut captures = BTreeSet::new();
                for e in &h.events {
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
                        let history::Action::Borrow { source, .. } = h.events[id].action else {
                            bail!("format operand")
                        };
                        let lit = shape.template.context("missing format string")?;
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
                        Write { target, .. } if target.token != m.f.bindings[target.slot].token => {
                            add(target.token.start, Subject::Slot(target.slot))
                        }
                        Read {
                            mode: history::Mode::Update,
                            ..
                        } => {}
                        Borrow { .. } if captures.contains(&id) => {}
                        Read { source, .. } | Borrow { source, .. } => {
                            add(source.token.start, Subject::Slot(source.slot))
                        }
                        Call { path, .. } => {
                            let id = if m.visits.len() == 1 { id } else { path.start };
                            grid.call_colors
                                .entry(path.start)
                                .or_insert(Subject::Call(id).color());
                            let mut at = path.start;
                            let mut count = 0;
                            for token in tokenize(file.snippet(path), FrontmatterAllowed::No) {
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
        let subjects = links.by_start.remove(&offset);
        let class = match token.kind {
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
        if class == "kw" && matches!(raw, "if" | "else" | "match") && grid.rows[row].visible != 0 {
            grid.controls.insert(
                offset,
                Site {
                    start: offset,
                    end,
                    first: row + 1,
                    last: row + 1,
                },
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
            if !piece.is_empty() && needs_span && at.visible != 0 {
                let node = spans
                    .remove(&(at.visible, at.units(offset)))
                    .context("missing span")?;
                let mut tag = Tag::open(node, "tspan")?;
                if !class.is_empty() {
                    tag.expect("class", class)?;
                }
                ensure!(text(node)? == visible_text(piece), "span boundaries");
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
    height: Px,
) -> Result<Grid> {
    let (width, mut roots) = xml::panel(doc, "code", height)?;
    let group = roots.next().context("missing code")?;
    ensure!(roots.next().is_none(), "extra source layer");
    let mut tag = Tag::open(group, "g")?;
    tag.expect("id", "code")?;
    tag.finish()?;
    let mut elements = group.children();
    let headers: BTreeSet<_> = bodies
        .iter()
        .filter(|m| m.has_columns())
        .map(|m| m.top)
        .collect();
    let mut ends: BTreeSet<_> = bodies
        .iter()
        .flat_map(|m| &m.visits)
        .flat_map(|h| &h.turns)
        .flat_map(|t| [t.fork.test.last, t.fork.extent.last])
        .collect();
    for (p, _) in bodies.iter().filter_map(|m| m.iteration) {
        ends.extend(p.syntax.outer.first..=p.syntax.outer.last);
    }
    let mut spans = Spans::new();
    let mut rows: Vec<Row> = vec![];
    let digits = (file.lines.len() - file.hidden.len()).to_string().len();
    let mut expected_width = 160;
    let mut visible = 0;
    let mut previous: Option<usize> = None;
    for (i, raw) in file.text.split('\n').enumerate() {
        let start = file.lines[i];
        let mut row = Row {
            start,
            content: start + raw.len(),
            end: start + raw.len(),
            visible: 0,
            first: 0,
            last: 0,
            offsets: vec![],
            tracks: BTreeSet::new(),
        };
        if !file.hidden.contains(&(i + 1)) {
            visible += 1;
            row.visible = visible;
            let line = elements.next().context("missing code line")?;
            let (center, tracks) = read_line(line, visible, digits, &mut spans, raw)?;
            // Every advertised track must be occupied (see complete).
            ensure!(
                (1..=height / 36 + 1).contains(&tracks),
                "invalid track count"
            );
            let half = (tracks - 1) * 18;
            row.first = center - half;
            row.last = center + half;
            let header = if headers.contains(&(i + 1)) { 36 } else { 0 };
            if let Some(p) = previous {
                let above = &rows[p];
                let mid = (above.first + above.last) / 2;
                // Both extremes must be nearer to their own text.
                ensure!(
                    mid + center >= 2 * above.last + 18 && mid + center <= 2 * row.first - 18,
                    "ambiguous source row"
                );
                let room = row.first - above.last;
                let pitch = if ends.contains(&(p + 1)) || ends.contains(&(i + 1)) {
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
            previous = Some(i);
            expected_width = expected_width.max(
                32 + 9
                    * (digits + 3 + raw.width() + 4 * raw.bytes().filter(|&b| b == b'\t').count()),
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
        }
        rows.push(row);
    }
    if let Some(p) = previous {
        ensure!(rows[p].last == height - 30, "last baseline");
    } else {
        ensure!(height == 50, "empty page height");
    }
    ensure!(
        elements.next().is_none() && expected_width as Px == width,
        "extra row or wrong width"
    );
    let mut grid = Grid {
        rows,
        controls: BTreeMap::new(),
        call_colors: BTreeMap::new(),
    };
    let links = Links::gather(file, bodies, &mut grid)?;
    tokens(file, &mut grid, links, spans)?;
    Ok(grid)
}
