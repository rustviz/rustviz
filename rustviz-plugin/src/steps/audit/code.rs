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
    pub call_colors: BTreeMap<usize, usize>,
    selectors: BTreeMap<(usize, usize), Vec<Site>>,
}

impl Grid {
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
                    tracks: BTreeSet::new(),
                }
            })
            .collect();
        Self {
            rows,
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

    pub fn row(&self, y: Px) -> usize {
        self.rows.partition_point(|r| r.last < y) + 1
    }

    pub fn use_track(&mut self, row: usize, y: Px) -> Result<()> {
        let r = &mut self.rows[row - 1];
        ensure!(
            (r.first..=r.last).contains(&y) && (y - r.first) % 36 == 0,
            "off track at {y} on row {row}"
        );
        r.tracks.insert(y);
        Ok(())
    }

    pub fn complete(&self) -> Result<()> {
        for (i, r) in self.rows.iter().enumerate() {
            ensure!(
                r.last - r.first == 36 * (r.tracks.len().max(1) as Px - 1),
                "unused track on row {}",
                i + 1
            );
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
    ensure!(
        s.chars().eq(visible_text(raw)),
        "source changed on line {n}"
    );
    Ok((y - 5, tracks))
}

// Resolve each individual identifier, including every component of
// a path. A single spelling can have several module instantiations.
#[derive(Default)]
struct Links {
    by_start: BTreeMap<usize, Vec<(u32, Subject, usize)>>,
}

impl Links {
    fn gather(file: &File, bodies: &[Member<'_>], grid: &mut Grid) -> Result<Self> {
        let mut links = Self::default();
        for m in bodies {
            let mut add = |at: usize, subject: Subject| {
                if matches!(subject, Subject::Slot(s) if m.contract.omitted.contains(&s)) {
                    return;
                }
                links.by_start.entry(at).or_default().push((
                    m.owner,
                    subject,
                    match subject {
                        Subject::Slot(s) => Subject::Slot(m.contract.places.place(s).slot).color(),
                        _ => subject.color(),
                    },
                ));
            };
            for (i, b) in m.f.bindings.iter().enumerate() {
                add(b.token.start, Subject::Slot(i));
            }
            // Establish independently which operands are *inside*
            // the literal. Keep their exact underline ranges, but do
            // not expect an identifier span in a string token.
            let mut captures = BTreeSet::new();
            for e in m.h.events {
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
                    let source = match &m.h.events[id].action {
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
            for (id, e) in m.h.events.iter().enumerate() {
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
                    Borrow { .. } if captures.contains(&id) => {}
                    Read {
                        source,
                        field: Some(ref field),
                        ..
                    }
                    | Load {
                        source,
                        field: Some(ref field),
                        ..
                    }
                    | Store {
                        target: source,
                        field: Some(ref field),
                        ..
                    }
                    | WriteField {
                        target: source,
                        ref field,
                        ..
                    }
                    | Borrow {
                        source,
                        field: Some(ref field),
                        ..
                    } => {
                        add(source.token.start, Subject::Slot(source.slot));
                        if !field.prefix.is_empty() {
                            let key = (field.token.start, field.token.end);
                            let mut selectors = field.prefix.clone();
                            selectors.push(field.token);
                            ensure!(
                                grid.selectors
                                    .entry(key)
                                    .or_insert_with(|| selectors.clone())
                                    == &selectors,
                                "conflicting paths"
                            );
                        }
                        for token in field.tokens() {
                            add(
                                token.start,
                                Subject::Slot(
                                    m.contract
                                        .places
                                        .column(history::Subject::member(source.slot, field.index)),
                                ),
                            )
                        }
                    }
                    Read { source, .. } | Borrow { source, .. } | Load { source, .. } => {
                        add(source.token.start, Subject::Slot(source.slot))
                    }
                    Call { path, .. } if m.contract.calls.contains_key(&id) => {
                        grid.call_colors
                            .entry(path.start)
                            .or_insert(Subject::Call(id).color());
                        let mut at = path.start;
                        let mut count = 0;
                        for token in tokenize(
                            fragment(file, path).context("call name")?,
                            FrontmatterAllowed::No,
                        ) {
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
        Ok(links)
    }
}
fn tokens(file: &File, grid: &mut Grid, mut links: Links, mut spans: Spans<'_>) -> Result<()> {
    let mut offset = rustc_lexer::strip_shebang(&file.text).unwrap_or_default();
    let mut row = 0;
    for token in crate::steps::file::selector_tokens(&file.text[offset..], FrontmatterAllowed::Yes)
    {
        let end = offset + token.len as usize;
        let raw = &file.text[offset..end];
        if offset == grid.rows[row].end && matches!(token.kind, K::LineComment { doc_style: None })
        {
            offset = end;
            continue;
        }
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
        .filter(|m| m.contract.omitted.len() < m.contract.columns.len())
        .map(|m| m.top)
        .collect();
    let mut spans = Spans::new();
    let digits = file.lines.len().to_string().len();
    let mut expected_width = 160;
    let mut previous: Option<&Row> = None;
    for (i, row) in grid.rows.iter_mut().enumerate() {
        let start = row.start;
        let raw = &file.text[start..row.end];
        let line = elements.next().context("missing code line")?;
        let (center, tracks) = read_line(line, i + 1, digits, &mut spans, raw)?;
        // Every advertised track must be occupied (see complete).
        ensure!(
            (1..=height / 36 + 1).contains(&tracks),
            "invalid track count"
        );
        let half = (tracks - 1) * 18;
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
            ensure!(room >= 36 + header, "overlapping rows");
            ensure!(
                room == 36 + header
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
