//! Consume the exact set of visible marks. Check the actual ink
//! for each one, including connectors without hovers.
use super::*;
use super::{
    captions::{Caption, Fact},
    tracks::{Bounds, Geometry},
};
use unicode_width::UnicodeWidthStr;

struct Mark<'a> {
    el: Element<'a>,
    tag: Tag<'a>,
    kind: &'a str,
    caption: Option<Caption>,
}

impl<'a> Mark<'a> {
    fn read(el: Element<'a>, owner: u32, serial: &mut usize) -> Result<Self> {
        let mut tag = Tag::open(el, "g")?;
        let kind = tag.read("data-rv-kind")?;
        let caption = if matches!(kind, "connector" | "temporary") {
            None
        } else {
            tag.expect(
                "class",
                if kind == "fn" {
                    "tooltip-trigger fn-trigger"
                } else {
                    "tooltip-trigger"
                },
            )?;
            tag.expect("data-rv-body", owner.to_string())?;
            tag.expect("data-rv-id", format!("b{owner}m{serial}"))?;
            *serial += 1;
            Some(Caption::read(&mut tag)?)
        };
        Ok(Self {
            el,
            tag,
            kind,
            caption,
        })
    }

    fn caption(&self) -> Result<&Caption> {
        self.caption.as_ref().context("missing hover")
    }

    fn dates(&mut self, first: usize, last: usize) -> Result<()> {
        self.tag.expect("data-rv-line", first.to_string())?;
        self.tag.expect("data-rv-line-end", last.to_string())
    }

    fn subject(&mut self, g: &Grid, owner: u32, c: &Contract, p: Subject) -> Result<()> {
        let key = p.key(owner);
        self.tag.expect("data-rv-var", &key)?;
        self.tag.expect("data-hash", key)?;
        self.tag.expect("data-rv-label", c.name(p))?;
        let color = match p {
            Subject::Call(i) => g.call_colors[&c.calls[&i].1.start],
            Subject::Slot(s) => Subject::Slot(c.places.place(s).slot).color(),
            _ => p.color(),
        };
        self.tag.expect("style", ink(color))?;
        Ok(())
    }

    fn index(&self, prefix: char, owner: u32) -> Result<usize> {
        Ok(self
            .el
            .attribute("data-rv-var")
            .and_then(|s| s.strip_prefix(&format!("{prefix}{owner}-")))
            .context("wrong owner or subject")?
            .parse()?)
    }
}

#[derive(Default)]
struct Axis<'a> {
    dots: Vec<Mark<'a>>,
    strokes: Vec<Mark<'a>>,
}

fn heading(el: Element<'_>, y: Px, name: &str) -> Result<Px> {
    let mut t = Tag::open(el, "text")?;
    ensure!(text(el)? == name, "wrong label");
    t.expect("class", "label")?;
    t.expect("text-anchor", "middle")?;
    t.expect("y", y.to_string())?;
    let x = t.coord("x")?;
    t.finish()?;
    Ok(x)
}

fn dot(
    el: Element<'_>,
    x: Px,
    drop: bool,
    through: bool,
    geo: &mut Geometry,
    label: Option<String>,
) -> Result<Px> {
    let mut marks = el.children();
    let circle = marks.next().context("missing dot")?;
    let y = number(circle.attribute("cy").context("dot center")?)?;
    leaf(
        circle,
        "circle",
        &[
            ("cx", &x.to_string()),
            ("cy", &y.to_string()),
            ("r", "6"),
            ("fill", "var(--ink)"),
        ],
    )?;
    if drop {
        let corners = format!("{},{} {},{} {},{}", x - 4, y - 2, x + 4, y - 2, x, y + 4);
        leaf(
            marks.next().context("missing destruction mark")?,
            "polygon",
            &[("class", "notch"), ("points", &corners)],
        )?;
    }
    if through {
        let rays = format!(
            "M {} {} v 8 M {} {} l 7 4 M {} {} l 7 -4",
            x + 10,
            y - 14,
            x + 7,
            y - 12,
            x + 7,
            y - 8
        );
        leaf(
            marks.next().context("missing star")?,
            "path",
            &[
                ("d", &rays),
                ("fill", "none"),
                ("stroke", "var(--ink)"),
                ("stroke-width", "2"),
                ("stroke-linecap", "round"),
            ],
        )?;
    }
    if let Some(name) = label {
        let (_, hi) = geo.label(
            marks.next().context("missing field label")?,
            None,
            &name,
            y + 4,
            false,
        )?;
        ensure!(hi + 11 == x, "displaced field label");
    }
    ensure!(marks.next().is_none(), "extra shape on dot");
    Ok(y)
}

// Match whole changes, allowing adjacent changes to share a dot
// on their common row. A replacement must accompany its receipt.
fn dots(
    history: &Facts<'_>,
    grid: &mut Grid,
    geo: &mut Geometry,
    slot: Slot,
    contract: &Contract,
    axis: Vec<Mark<'_>>,
) -> Result<BTreeMap<Px, Option<Access>>> {
    let col = &contract.columns[slot];
    let mut changes = col.changes.as_slice();
    let x = geo.columns[&slot];
    let mut states = BTreeMap::new();
    let mut previous = 0;
    for mut mark in axis {
        let row = changes.first().context("extra dot")?.row;
        let count = mark.caption()?.items.len();
        let (mut n, mut words) = (0, 0);
        let mut drop = None;
        while words < count {
            let change = changes.get(n).context("extra dot text")?;
            ensure!(change.row == row, "different rows on one dot");
            // At a common height all reads take the same value.
            // A self-transfer arrives here at its Write, never as a
            // second Read. A closure can only be the last change.
            if n > 0 && change.after.is_some() {
                ensure!(
                    !matches!(change.words[0].fact, Fact::Release(_))
                        && matches!(history.events[change.order].action,
                        history::Action::Read { source, .. }|history::Action::Borrow{source,..} if source.slot == geo.binding(slot)),
                    "write on an occupied dot"
                );
            }
            if let Some(d) = change.destruction {
                ensure!(drop.replace(d).is_none(), "two drops on one dot");
            }
            n += 1;
            words += change.words.len();
        }
        let (group, rest) = changes.split_at(n);
        changes = rest;
        mark.caption()?
            .verify(grid, group.iter().flat_map(|c| &c.words))?;
        mark.dates(row, row)?;
        if let Some(d) = drop {
            mark.tag.expect("data-rv-drop", "true")?;
            mark.tag.expect("data-rv-destruction", d.to_string())?;
        }
        mark.tag.finish()?;
        // The consumer gives us the installation date and the
        // source instruction gives us the access date. Require
        // exactly one star on that column and no unrelated dot.
        // A release is ordered immediately after its last use. The
        // two can therefore have the same event index. Only the
        // event's own change can pay for its access to the pointee.
        let through = group.iter().any(|c| {
            let Fact::Event(_) = c.words[0].fact else {
                return false;
            };
            match &history.events[c.order].action {
                history::Action::Load { source, field, .. }
                | history::Action::Store {
                    target: source,
                    field,
                    ..
                } => contract.places.column(source.subject(field.as_ref())) == slot,
                _ => false,
            }
        });
        ensure!(!through || group.len() == 1, "combined indirect accesses");
        let label = geo.dot_label(slot, group)?;
        let y = dot(mark.el, x, drop.is_some(), through, geo, label)?;
        grid.use_track(row, y)?;
        geo.dot(slot, y, group)?;
        ensure!(y > previous, "dots out of order");
        previous = y;
        states.insert(y, group.last().context("empty dot")?.after);
    }
    ensure!(changes.is_empty() && !states.is_empty(), "missing dot");
    Ok(states)
}

// A reference can lose its referent at a dot on a later column.
// Measure all dots first, then cut at precisely that height.
fn strokes(
    grid: &Grid,
    x: Px,
    invalid: Option<Px>,
    states: BTreeMap<Px, Option<Access>>,
    col: &Column,
    strokes: Vec<Mark<'_>>,
) -> Result<()> {
    // A stop can come from another column. Keep the whole set
    // apart from the cuts needed just to fit the answers.
    let mut stops: BTreeSet<Px> = states.keys().copied().collect();
    let (&first, &last) = (stops.first().unwrap(), stops.last().unwrap());
    let mut stop = |y| {
        if first < y && y < last {
            stops.insert(y);
        }
    };
    if let Some(y) = invalid {
        stop(y);
    }
    // Count all later declarations of this spelling. If one spans
    // the entire row, the older binding stays hidden. Otherwise its
    // selection changes somewhere on that row, possibly twice.
    let mut cover = BTreeMap::<usize, (usize, usize)>::new();
    for &(from, to) in &col.shadows {
        let (_, entering) = cover.entry(from).or_default();
        if to != Some(from) {
            *entering += 1;
            if let Some(end) = to {
                cover.entry(end).or_default().0 += 1;
            }
        }
    }
    let mut count = 0usize;
    let mut hidden = BTreeMap::new();
    for (row, (leaving, entering)) in cover {
        count = count
            .checked_sub(leaving)
            .context("scope restoration without hiding")?;
        if count == 0 {
            stop(grid.first(row));
            stop(grid.last(row));
            hidden.insert(grid.first(row), false);
            hidden.insert(grid.last(row), entering != 0);
        }
        count += entering;
    }
    // A let can put an event above its semicolon. Its explanation
    // reaches the first track. Its name is certain by the last.
    let scope = col
        .scope
        .as_ref()
        .map(|(site, word)| (grid.first(site.last), site, word));
    if let Some((y, site, _)) = scope {
        if first < y {
            stop(y);
            stop(grid.last(site.last));
        }
    }
    let mut boundaries = stops.clone();
    let mut starts = BTreeMap::new();
    for g in &col.intervals {
        let a = grid.last(g.first - 1);
        let b = grid.first(g.last);
        ensure!(
            a < b && starts.insert(a, (b, g)).is_none(),
            "overlapping gaps"
        );
        boundaries.extend([a, b]);
    }
    // Test each row between the surrounding stops. The part after
    // a stop belongs to the next row. Two stops on one row enclose
    // no row start, so there can be no settled ink between them.
    let mut settled = BTreeSet::new();
    let cuts: Vec<_> = boundaries.iter().copied().collect();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if starts.contains_key(&a) || scope.is_some_and(|(end, _, _)| a < end) {
            continue;
        }
        let above = grid.row(*stops.range(..=a).next_back().unwrap());
        let below = grid.row(*stops.range(b..).next().unwrap());
        let (mut from, mut previous) = (a, None);
        for row in above + 1..=below {
            let to = if row == below {
                b
            } else {
                grid.last(row).min(b)
            };
            if to <= from {
                continue;
            }
            let known = !col
                .unsettled
                .iter()
                .any(|&(mark, change)| (mark + 1..=change).contains(&row));
            if previous.replace(known) != Some(known) {
                boundaries.insert(from);
                if known {
                    settled.insert(from);
                }
            }
            from = to;
        }
    }
    let mut lines = strokes.into_iter();
    for (&a, &b) in boundaries.iter().zip(boundaries.iter().skip(1)) {
        let state = states
            .range(..=a)
            .next_back()
            .and_then(|(_, v)| *v)
            .context("stroke outside lifetime")?;
        let state = match (hidden.range(..=a).next_back(), state) {
            _ if invalid.is_some_and(|y| y <= a) => Access::None,
            (Some((_, true)), Access::Read | Access::ReadWrite) => Access::Hidden,
            _ => state,
        };
        let mut mark = lines.next().context("missing stroke")?;
        let pending = scope.filter(|&(end, _, _)| a < end);
        let full = starts.contains_key(&a) || settled.contains(&a);
        if let Some((end, g)) = starts.remove(&a) {
            ensure!(
                mark.kind == "line" && pending.is_none(),
                "wrong insertion interval"
            );
            ensure!(end == b && state == g.state, "gap crosses a change");
            mark.dates(g.first - 1, g.last)?;
            mark.caption()?.verify(grid, [&g.word])?;
        } else if settled.contains(&a) {
            ensure!(mark.kind == "connector", "unexpected hover");
            mark.tag.expect("pointer-events", "none")?;
        } else {
            mark.tag.expect("opacity", "0.32")?;
            if let Some((end, decl, word)) = pending {
                ensure!(
                    mark.kind == "scope" && b <= end,
                    "missing scope explanation"
                );
                mark.dates(decl.first, decl.last)?;
                mark.caption()?.verify(grid, [word])?;
            } else {
                ensure!(mark.kind == "connector", "unexpected hover");
                mark.tag.expect("pointer-events", "none")?;
            }
        }
        stroke(mark, x, a, b, state, full)?;
    }
    ensure!(
        lines.next().is_none() && starts.is_empty(),
        "extra stroke or missing gap"
    );
    Ok(())
}
fn stroke(mut m: Mark<'_>, x: Px, a: Px, b: Px, state: Access, full: bool) -> Result<()> {
    let class = match state {
        Access::ReadWrite => "full_privilege",
        Access::Read => "partial_privilege",
        Access::Hidden => "hidden",
        Access::None => "full_privilege_uninit",
    };
    if full {
        m.tag.expect("data-rv-state", class)?;
    }
    m.tag.expect("stroke", "var(--ink)")?;
    m.tag.expect("fill", "none")?;
    m.tag.finish()?;
    let mut paths = m.el.children();
    let mut take = || paths.next().context("missing vertical stroke");
    let points = |x| format!("{x},{a} {x},{b}");
    if m.kind != "connector" {
        leaf(
            take()?,
            "polyline",
            &[
                ("class", "hit"),
                ("stroke-width", "13"),
                ("points", &points(x)),
            ],
        )?;
    }
    if state == Access::Hidden {
        leaf(
            take()?,
            "polyline",
            &[
                ("points", &points(x)),
                ("stroke-width", "4"),
                ("stroke-linecap", "round"),
                ("stroke-dasharray", "0 7"),
            ],
        )?;
    } else if state == Access::ReadWrite {
        leaf(
            take()?,
            "polyline",
            &[("stroke-width", "5"), ("points", &points(x))],
        )?;
    } else {
        for at in [x - 2, x + 2] {
            let raw = points(at);
            let mut attrs = vec![("stroke-width", "1.6"), ("points", raw.as_str())];
            if state == Access::None {
                attrs.push(("stroke-dasharray", "4 3"));
            }
            leaf(take()?, "polyline", &attrs)?;
        }
    }
    ensure!(paths.next().is_none(), "extra stroke");
    Ok(())
}

fn arrows(
    grid: &mut Grid,
    geo: &mut Geometry,
    owner: u32,
    c: &Contract,
    arrows: Vec<Mark<'_>>,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    for mut mark in arrows {
        let id = match mark.caption()?.items[0].fact {
            Fact::Event(i) | Fact::Direct(i, _) => i,
            Fact::Release(k) => geo.release(k)?,
            _ => bail!("arrow without event"),
        };
        ensure!(seen.insert(id), "repeated arrow");
        let t = c.transfers.get(&id).context("unexpected arrow")?;
        mark.subject(grid, owner, c, t.from)?;
        mark.dates(t.row, t.row)?;
        mark.caption()?.verify(grid, [&t.word])?;
        mark.tag.expect("data-rv-to", t.to.key(owner))?;
        mark.tag.expect("data-rv-to-label", c.name(t.to))?;
        mark.tag.expect(
            "data-rv-event",
            if t.from == Subject::Caller {
                "init_ref_param"
            } else if matches!(t.word.fact, Fact::Release(_)) {
                "end_borrow"
            } else if matches!(
                t.word.claim,
                Claim::Borrow { .. } | Claim::CallBorrow { .. }
            ) {
                "borrow"
            } else if t.moves {
                "move"
            } else {
                "copy"
            },
        )?;
        mark.tag.finish()?;
        let y = geo
            .route(mark.el, id, t)
            .with_context(|| format!("route of event {id}"))?;
        grid.use_track(t.row, y)?;
    }
    ensure!(seen.len() == c.transfers.len(), "missing arrow");
    Ok(())
}

fn diamond(
    mark: &mut Mark<'_>,
    grid: &mut Grid,
    geo: &mut Geometry,
    owner: u32,
    c: &Contract,
    free: &mut BTreeSet<Fact>,
) -> Result<()> {
    let id = mark.index('d', owner)?;
    let descriptor = c.builds.get(&id).context("unassigned diamond")?;
    let number = descriptor.number;
    let port = Subject::Build(id, number);
    mark.subject(grid, owner, c, port)?;
    let [hit, outline, label] = children(mark.el)?;
    let mut numeral = Tag::open(label, "text")?;
    numeral.expect("class", "label")?;
    numeral.expect("style", "font-size:12px")?;
    numeral.expect("text-anchor", "middle")?;
    ensure!(text(label)? == number.to_string(), "wrong diamond number");
    let x = numeral.coord("x")?;
    let y = numeral.coord("y")? - 4;
    numeral.finish()?;
    let r = 9 + 6 * number.to_string().len() as Px;
    leaf(
        hit,
        "rect",
        &[
            ("width", &(2 * r).to_string()),
            ("height", "28"),
            ("fill", "transparent"),
            ("x", &(x - r).to_string()),
            ("y", &(y - 14).to_string()),
        ],
    )?;
    let corners = format!(
        "{x},{} {},{y} {x},{} {},{y}",
        y - 13,
        x + r - 2,
        y + 13,
        x - r + 2
    );
    leaf(
        outline,
        "polygon",
        &[
            ("points", &corners),
            ("fill", "var(--rv-bg)"),
            ("stroke", "var(--ink)"),
            ("stroke-width", "2"),
        ],
    )?;
    let row = if let Some(event) = geo.sign(port, x, y)? {
        let t = &c.transfers[&event];
        let identity = (t.from == port).then_some(&descriptor.identity);
        mark.caption()?
            .verify(grid, std::iter::once(&t.word).chain(identity))?;
        t.row
    } else {
        let key = mark.caption()?.items[0].fact;
        let (which, row, sentence) = c.loose.get(&key).context("extra diamond")?;
        ensure!(
            port == *which && free.insert(key),
            "wrong or repeated standalone diamond"
        );
        let identity = (key == Fact::Event(id)).then_some(&descriptor.identity);
        mark.caption()?
            .verify(grid, std::iter::once(sentence).chain(identity))?;
        geo.payment(key, y)?;
        *row
    };
    grid.use_track(row, y)?;
    mark.dates(row, row)
}

fn signs(
    grid: &mut Grid,
    geo: &mut Geometry,
    owner: u32,
    c: &Contract,
    signs: Vec<Mark<'_>>,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut free = BTreeSet::new();
    for mut mark in signs {
        if mark.kind == "build" {
            diamond(&mut mark, grid, geo, owner, c, &mut free)?;
            mark.tag.finish()?;
            continue;
        }
        let id = mark.index('f', owner)?;
        ensure!(c.calls.contains_key(&id), "unknown call");
        mark.subject(grid, owner, c, Subject::Call(id))?;
        let [hit, glyph] = children(mark.el)?;
        let mut t = Tag::open(glyph, "text")?;
        t.expect("class", "fn-sign")?;
        t.expect("text-anchor", "middle")?;
        ensure!(text(glyph)? == "ƒ", "wrong function sign");
        let x = t.coord("x")?;
        let y = t.coord("y")? - 6;
        t.finish()?;
        leaf(
            hit,
            "rect",
            &[
                ("width", "20"),
                ("height", "26"),
                ("fill", "transparent"),
                ("x", &(x - 10).to_string()),
                ("y", &(y - 13).to_string()),
            ],
        )?;
        let row = if let Some(event) = geo.sign(Subject::Call(id), x, y)? {
            let tr = &c.transfers[&event];
            mark.caption()?.verify(grid, &tr.sign)?;
            // A bare ƒ dates the operand. An explicit result sentence
            // also dates the later call, even without an outgoing arrow.
            for sentence in &tr.sign {
                if let Fact::Event(k) = sentence.fact {
                    geo.date(k, y)?;
                }
            }
            tr.row
        } else {
            let (row, dest, sentence) = c.free.get(&id).context("extra sign")?;
            ensure!(seen.insert(id), "repeated free sign");
            mark.caption()?.verify(grid, [sentence])?;
            geo.date(id, y)?;
            geo.forward(id, *dest, *row, x, y);
            *row
        };
        grid.use_track(row, y)?;
        mark.dates(row, row)?;
        mark.tag.finish()?;
    }
    ensure!(
        seen.len() == c.free.len() && free.len() == c.loose.len(),
        "missing free sign"
    );
    Ok(())
}

// The bracket is itself a statement about which columns
// belong together. Measure it against the headings and the
// owner's closing dot, with its gutter inside the allotted room.
fn bracket(
    geo: &Geometry,
    c: &Contract,
    y: Px,
    owner: u32,
    family: &[Slot],
    shade: Element<'_>,
    brace: Element<'_>,
) -> Result<()> {
    let first = family[0];
    let last = family[family.len() - 1];
    let side = |s: Slot| (8 * c.columns[s].label.width() as Px).max(42);
    let left = geo.columns[&first] - side(first);
    let right = geo.columns[&last] + side(last);
    let top = y - 27;
    let bottom = geo.closed.get(&first).context("unclosed group")? + 12;
    let subject = Subject::Slot(first);
    let paint = format!("var(--rv-c{})", subject.color());
    leaf(
        shade,
        "rect",
        &[
            ("data-rv-family", &subject.key(owner)),
            ("pointer-events", "none"),
            ("x", &left.to_string()),
            ("y", &top.to_string()),
            ("width", &(right - left).to_string()),
            ("height", &(bottom - top).to_string()),
            ("rx", "9"),
            ("fill", &paint),
            ("opacity", "0.07"),
        ],
    )?;
    leaf(
        brace,
        "path",
        &[
            ("pointer-events", "none"),
            (
                "d",
                &format!("M {} {} v -5 H {} v 5", left + 12, y - 16, right - 12),
            ),
            ("stroke", &paint),
            ("stroke-width", "1.5"),
            ("fill", "none"),
        ],
    )
}

fn body(grid: &mut Grid, member: &Member<'_>, group: Element<'_>, width: Px) -> Result<Bounds> {
    let owner = member.owner;
    let contract = &member.contract;
    let mut tag = Tag::open(group, "g")?;
    tag.expect("data-rv-owner", owner.to_string())?;
    tag.finish()?;
    let mut contents = group.children();
    let mut geo = Geometry::new(width, &member.h, contract)?;
    let mut serial = 0;
    let y = grid.first(member.top) - 36 + 5;
    let mut columns = BTreeMap::new();
    let mut frames = vec![];
    for (&root, family) in &contract.places.families {
        if family.len() > 1 && !contract.omitted.contains(&root) {
            ensure!(
                family.iter().all(|s| !contract.omitted.contains(s)),
                "missing group member"
            );
            frames.push((
                family,
                contents.next().context("missing group background")?,
                contents.next().context("missing bracket")?,
            ));
        }
    }
    for s in contract.places.order(contract.columns.len()) {
        let col = &contract.columns[s];
        if contract.omitted.contains(&s) {
            continue;
        }
        let mut m = Mark::read(
            contents.next().context("missing column")?,
            owner,
            &mut serial,
        )?;
        m.subject(grid, owner, contract, Subject::Slot(s))?;
        if col.title.is_empty() {
            ensure!(m.kind == "temporary", "wrong temporary header");
        } else {
            ensure!(m.kind == "header", "wrong binding header");
            m.caption()?.verify(grid, &col.title)?;
            m.dates(member.top, member.top)?;
        }
        m.tag.finish()?;
        let [label] = children(m.el)?;
        let x = heading(label, y, &col.label)?;
        let room = (8 * col.label.width() as Px + 4).max(52);
        ensure!(x - room >= geo.bounds.right, "overlapping labels");
        geo.bounds.include(x - room, x + room);
        geo.columns.insert(s, x);
        columns.insert(s, Axis::default());
    }
    let mut routes = vec![];
    let mut glyphs = vec![];
    let mut layer = 0;
    for el in contents {
        let mut m = Mark::read(el, owner, &mut serial)?;
        let z = match m.kind {
            "line" | "scope" | "connector" => 1,
            "arrow" => 2,
            "dot" => 3,
            "fn" | "build" => 4,
            kind => bail!("unknown mark {kind}"),
        };
        ensure!(z >= layer, "changed paint order");
        layer = z;
        match z {
            2 => routes.push(m),
            4 => glyphs.push(m),
            _ => {
                let slot = m.index('v', owner)?;
                let axis = columns.get_mut(&slot).context("unknown column")?;
                m.subject(grid, owner, contract, Subject::Slot(slot))?;
                if z == 1 {
                    axis.strokes.push(m);
                } else {
                    axis.dots.push(m);
                }
            }
        }
    }
    let mut lines = vec![];
    for (slot, axis) in columns {
        let states = dots(&member.h, grid, &mut geo, slot, contract, axis.dots)
            .with_context(|| format!("dots of column {slot}"))?;
        lines.push((slot, states, axis.strokes));
    }
    for (family, shade, brace) in frames {
        bracket(&geo, contract, y, owner, family, shade, brace)?;
    }
    // A self-transfer dates the move at the arrow and the write
    // at the dot. Either date may be required by another column.
    arrows(grid, &mut geo, owner, contract, routes)?;
    for (slot, mut states, paths) in lines {
        geo.states(&member.h, contract, slot, &mut states)?;
        let invalid = member
            .h
            .shared
            .references
            .values()
            .find(|r| r.slot == contract.places.place(slot).slot)
            .and_then(|r| r.lost.map(|lost| geo.invalid(&member.h, contract, r, lost)))
            .transpose()?;
        strokes(
            grid,
            geo.columns[&slot],
            invalid,
            states,
            &contract.columns[slot],
            paths,
        )
        .with_context(|| format!("lines of column {slot}"))?;
    }
    signs(grid, &mut geo, owner, contract, glyphs)?;
    geo.finish(width)
}

pub(super) fn inspect(
    doc: &Document<'_>,
    members: &[Member<'_>],
    grid: &mut Grid,
    height: Px,
) -> Result<Vec<(usize, u32)>> {
    let mut sizes = Vec::new();
    let (width, mut groups) = xml::panel(doc, "timeline", height)?;
    ensure!(width >= 128, "narrow panel");
    // Compare the actual horizontal extents of all bodies whose
    // physical row ranges overlap. The greatest right edge still
    // active is the strongest bound, even with nested definitions.
    let mut extents = std::collections::BinaryHeap::<(Px, usize)>::new();
    for m in members {
        let group = groups.next().context("missing body")?;
        if group.has_children() {
            sizes.push((group.range().len(), m.owner));
        }
        let area = body(grid, m, group, width).with_context(|| format!("body {}", m.owner))?;
        while extents.peek().is_some_and(|&(_, end)| end < m.top) {
            extents.pop();
        }
        if let Some(&(right, _)) = extents.peek() {
            ensure!(right <= area.left, "overlapping functions");
        }
        extents.push((area.right, m.f.body.block.last));
    }
    ensure!(groups.next().is_none(), "extra body");
    grid.complete()?;
    Ok(sizes)
}
