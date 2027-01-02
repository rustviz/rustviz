//! Consume the exact set of visible marks. Check the actual ink
//! for each one, including the complete hoverable column.
mod branch;
mod connections;
use super::*;
use super::{
    captions::{Caption, Fact, Sentence},
    tracks::{Bounds, Geometry},
};
use crate::steps::file::Listing as File;
pub(super) use branch::{forks, Fork};
use connections::{Declaration, Role};
use unicode_width::UnicodeWidthStr;

#[derive(Clone)]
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
        let caption = if matches!(kind, "temporary" | "fork") {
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
        self.tag
            .expect("data-rv-line", first.to_string())
            .with_context(|| {
                format!(
                    "{} {} on L{}, expected L{first}",
                    self.kind,
                    self.el.attribute("data-rv-id").unwrap_or(""),
                    self.el.attribute("data-rv-line").unwrap_or("?")
                )
            })?;
        self.tag.expect("data-rv-line-end", last.to_string())
    }

    fn subject(&mut self, g: &Grid, owner: u32, c: &Contract, p: Subject) -> Result<()> {
        let key = c.key(owner, p);
        self.tag.expect("data-rv-var", &key)?;
        self.tag.expect("data-hash", key)?;
        self.tag.expect("data-rv-label", c.name(p))?;
        if matches!(p, Subject::Slot(s) if c.columns[s].result()) {
            return self.tag.expect("style", "--ink:var(--rv-arrow)");
        }
        let color = match p {
            Subject::Call(i) => g.call_colors[&c.calls[&i].1.start],
            Subject::Slot(s) => Subject::Slot(c.places.place(s).slot).color(),
            _ => p.color(),
        };
        self.tag.expect("style", ink(color))?;
        Ok(())
    }

    fn header(
        mut self,
        grid: &mut Grid,
        owner: u32,
        c: &Contract,
        slot: Slot,
        top: usize,
    ) -> Result<Px> {
        let column = &c.columns[slot];
        self.subject(grid, owner, c, Subject::Slot(slot))?;
        if column.title.is_empty() {
            ensure!(self.kind == "temporary", "wrong temporary header");
        } else {
            ensure!(self.kind == "header", "wrong column title");
            self.caption()?.verify(grid, &column.title)?;
            self.dates(top, top)?;
        }
        self.tag.finish()?;
        let [label] = children(self.el)?;
        let title = if column.result() {
            Title::Expression
        } else {
            Title::Name
        };
        heading(label, grid.first(top) - 31, &column.label, title)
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

enum Title {
    Name,
    Expression,
}

fn heading(el: Element<'_>, y: Px, name: &str, title: Title) -> Result<Px> {
    let mut t = Tag::open(el, "text")?;
    ensure!(text(el)? == name, "wrong label");
    t.expect("class", "label")?;
    t.expect("text-anchor", "middle")?;
    if matches!(title, Title::Expression) {
        t.expect("style", "font-style:italic")?;
    }
    t.expect("y", y.to_string())?;
    let x = t.coord("x")?;
    t.finish()?;
    Ok(x)
}

fn dot(
    el: Element<'_>,
    x: Px,
    drop: Option<bool>,
    waiting: bool,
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
            ("r", if drop == Some(false) { "8" } else { "6" }),
            (
                "fill",
                if waiting {
                    "var(--rv-arrow)"
                } else {
                    "var(--ink)"
                },
            ),
        ],
    )?;
    if let Some(certain) = drop {
        let corners = format!("{},{} {},{} {},{}", x - 4, y - 2, x + 4, y - 2, x, y + 4);
        let tri = marks.next().context("missing destruction mark")?;
        if certain {
            leaf(tri, "polygon", &[("class", "notch"), ("points", &corners)])?;
        } else {
            leaf(
                tri,
                "polygon",
                &[
                    ("class", "possible"),
                    ("fill", "none"),
                    ("stroke", "var(--rv-drop-notch)"),
                    ("stroke-linejoin", "round"),
                    ("stroke-width", "2"),
                    ("points", &corners),
                ],
            )?;
        }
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
            (y, y + 4),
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
        let through = group
            .iter()
            .any(|c| c.through(history, &contract.places, slot));
        ensure!(!through || group.len() == 1, "combined indirect accesses");
        let label = geo.dot_label(slot, group)?;
        let y = dot(mark.el, x, drop.map(|_| true), false, through, geo, label)?;
        if through {
            grid.stars.insert(y);
        }
        grid.use_track(row, y, if through { 15 } else { 6 }, 6)?;
        geo.dot(slot, x, y, group)?;
        ensure!(y > previous, "dots out of order");
        if previous >= grid.first(row) {
            grid.pairs.insert((previous, y));
        }
        previous = y;
        states.insert(y, group.last().context("empty dot")?.after);
    }
    ensure!(changes.is_empty() && !states.is_empty(), "missing dot");
    Ok(states)
}

mod edits;
mod stretches;
use edits::Edits;
use stretches::Inside;

// Locate both edges of each change of selection between edits.
fn lookup(grid: &Grid, edits: &Edits, col: &Column) -> Result<BTreeMap<Px, bool>> {
    let mut cover = BTreeMap::<(Px, Px), (usize, usize)>::new();
    for &(from, to) in &col.shadows {
        let opening = edits.phase(grid, from);
        let closing = to.map(|s| edits.phase(grid, s));
        let (_, entering) = cover.entry(opening).or_default();
        if closing != Some(opening) {
            *entering += 1;
            if let Some(end) = closing {
                cover.entry(end).or_default().0 += 1;
            }
        }
    }
    let mut count = 0usize;
    let mut hidden = BTreeMap::new();
    for ((top, bottom), (leaving, entering)) in cover {
        count = count
            .checked_sub(leaving)
            .context("scope restoration without hiding")?;
        if count == 0 {
            hidden.insert(top, false);
            hidden.insert(bottom, entering != 0);
        }
        count += entering;
    }
    Ok(hidden)
}

fn selection(hidden: &BTreeMap<Px, bool>, at: Px, state: Access) -> Access {
    match (hidden.range(..=at).next_back(), state) {
        (Some((_, true)), Access::Read | Access::ReadWrite) => Access::Hidden,
        _ => state,
    }
}

// A reference can lose its referent at a dot on a later column.
// Measure all dots first, then cut at precisely that height.
fn strokes(
    grid: &Grid,
    edits: &Edits,
    inside: &Inside<'_>,
    x: Px,
    invalid: &BTreeMap<Px, Px>,
    extra: &BTreeMap<history::Position, &branch::Gap>,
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
    for &y in invalid.keys() {
        stop(y);
    }
    let hidden = lookup(grid, edits, col)?;
    for &y in hidden.keys() {
        stop(y);
    }
    let declaration = Declaration::at(grid, edits, col, first);
    let mut boundaries = stops.clone();
    let mut starts = BTreeMap::new();
    for g in &col.intervals {
        let (a, b) = match g.inline {
            Some(p) => edits.bounds(p)?,
            None => (grid.last(g.first - 1), grid.first(g.last)),
        };
        ensure!(
            a < b && starts.insert(a, (b, g)).is_none(),
            "overlapping gaps"
        );
        boundaries.extend([a, b]);
    }
    let mut lines = strokes.into_iter();
    let mut read = |a, b, role: Role<'_, Interval>| {
        let state = states
            .range(..=a)
            .next_back()
            .and_then(|(_, v)| *v)
            .context("stroke outside lifetime")?;
        let mut state = if invalid
            .range(..=a)
            .next_back()
            .is_some_and(|(_, &next)| a < next)
        {
            Access::None
        } else {
            selection(&hidden, a, state)
        };
        let mut mark = lines.next().context("missing stroke")?;
        let full = match role {
            Role::Answer(g) => {
                ensure!(mark.kind == "line", "wrong insertion interval");
                let word = if let Some(ext) = extra.get(&(g.first, g.inline)) {
                    ensure!(
                        state == ext.actual && ext.state == g.state && ext.last == g.last,
                        "wrong pre-edit state"
                    );
                    state = ext.state;
                    &ext.word
                } else {
                    ensure!(state == g.state, "wrong state at gap");
                    &g.word
                };
                mark.answer(grid, g.first, g.last, g.inline, word, None)?;
                true
            }
            Role::Scope(decl, word) => {
                ensure!(mark.kind == "scope", "missing scope explanation");
                mark.dates(decl.first, decl.last)?;
                mark.caption()?.verify(grid, [word])?;
                false
            }
            Role::Link(full) => {
                ensure!(mark.kind == "connector", "missing expression fact");
                let (fact, access) = inside.fact(grid, a, b, Some(invalid))?;
                ensure!(
                    selection(&hidden, a, access) == state,
                    "connector ink contradicts its account"
                );
                mark.dates(grid.row(a), grid.row(b))?;
                let name = (state == Access::Hidden)
                    .then(|| inside.spelling())
                    .transpose()?;
                mark.caption()?
                    .verify(grid, [&fact].into_iter().chain(name.as_ref()))?;
                full
            }
        };
        stroke(mark, x, a, b, state, full)
    };
    for (&a, &b) in boundaries.iter().zip(boundaries.iter().skip(1)) {
        if let Some((end, g)) = starts.remove(&a) {
            ensure!(
                end == b && declaration.is_none_or(|d| d.last <= a),
                "gap crosses a change"
            );
            read(a, b, Role::Answer(g))?;
        } else {
            let top = *stops
                .range(..=a)
                .next_back()
                .context("line above lifetime")?;
            let bottom = *stops.range(b..).next().context("line below lifetime")?;
            connections::read(
                grid,
                top..bottom,
                a..b,
                declaration,
                |row| connections::settled(col, row),
                &mut read,
            )?;
        }
    }
    ensure!(
        lines.next().is_none() && starts.is_empty(),
        "extra stroke or missing gap"
    );
    Ok(())
}
fn stroke(m: Mark<'_>, x: Px, a: Px, b: Px, state: Access, full: bool) -> Result<()> {
    segment(
        m.el,
        m.tag,
        Some([(x, a), (x, b)]),
        (x, a),
        (x, b),
        state,
        full,
    )
}

fn segment(
    el: Element<'_>,
    mut tag: Tag<'_>,
    hit: Option<[(Px, Px); 2]>,
    (x, a): (Px, Px),
    (y, b): (Px, Px),
    state: Access,
    full: bool,
) -> Result<()> {
    let class = match state {
        Access::Waiting => "result",
        Access::Control => "control",
        Access::ReadWrite => "full_privilege",
        Access::Read => "partial_privilege",
        Access::Hidden => "hidden",
        Access::None => "full_privilege_uninit",
    };
    if full || matches!(state, Access::Control | Access::Waiting) {
        tag.expect("data-rv-state", class)?;
    } else {
        tag.expect("opacity", "0.32")?;
    }
    tag.expect(
        "stroke",
        if state == Access::Waiting {
            "var(--rv-arrow)"
        } else {
            "var(--ink)"
        },
    )?;
    tag.expect("fill", "none")?;
    tag.finish()?;
    let mut paths = el.children();
    let mut take = || paths.next().context("missing vertical stroke");
    let points = |u: Px| format!("{u},{a} {},{b}", y + (u - x));
    if let Some([(u, c), (v, d)]) = hit {
        leaf(
            take()?,
            "polyline",
            &[
                ("class", "hit"),
                ("stroke-width", "13"),
                ("points", &format!("{u},{c} {v},{d}")),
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
    } else if matches!(state, Access::ReadWrite | Access::Control | Access::Waiting) {
        let thickness = if state == Access::ReadWrite { "5" } else { "2" };
        let shape = points(x);
        let mut attrs = vec![("stroke-width", thickness), ("points", shape.as_str())];
        if x != y {
            attrs.push(("stroke-linecap", "round"));
        }
        leaf(take()?, "polyline", &attrs)?;
    } else {
        for at in [x - 2, x + 2] {
            let u = y + at - x;
            let raw = match (at - x) * (x - y).signum() {
                2 => format!("{at},{a} {at},{} {u},{}", a + 2, b + 2),
                -2 => format!("{at},{} {u},{} {u},{b}", a - 2, b - 2),
                _ => points(at),
            };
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
            fact @ (Fact::At(..)
            | Fact::StoreAt(_)
            | Fact::DirectAt(_)
            | Fact::ReleaseAt(..)
            | Fact::ReleaseOn(..)) => *c.printed.get(&fact).context("unknown occurrence")?,
            Fact::Release(k) => geo.release(k)?,
            _ => bail!("arrow without event"),
        };
        ensure!(seen.insert(id), "repeated arrow");
        let t = c.transfers.get(&id).context("unexpected arrow")?;
        mark.subject(grid, owner, c, t.from)?;
        mark.dates(t.row, t.row)?;
        mark.caption()?.verify(grid, [&t.word])?;
        mark.tag.expect("data-rv-to", c.key(owner, t.to))?;
        mark.tag.expect("data-rv-to-label", c.name(t.to))?;
        mark.tag.expect(
            "data-rv-event",
            if t.from == Subject::Caller {
                "init_ref_param"
            } else if matches!(
                t.word.fact,
                Fact::Release(_) | Fact::ReleaseAt(..) | Fact::ReleaseOn(..)
            ) {
                "end_borrow"
            } else if matches!(
                t.word.claim,
                Claim::Borrow { .. }
                    | Claim::CallBorrow { .. }
                    | Claim::FieldBorrow { .. }
                    | Claim::ReturnBorrow(_)
            ) {
                "borrow"
            } else if matches!(
                &t.word.claim,
                Claim::ReferenceResult {
                    form: crate::steps::words::ResultForm::Converted,
                    ..
                } | Claim::SliceRead(..)
            ) {
                "slice"
            } else if t.moves {
                "move"
            } else {
                "copy"
            },
        )?;
        mark.tag.finish()?;
        let (y, up, down) = geo
            .route(mark.el, id, t)
            .with_context(|| format!("route of event {id}"))?;
        grid.use_track(t.row, y, up, down)?;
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
    let head = mark.index('d', owner)?;
    let id = if c.printed.is_empty() {
        head
    } else {
        *c.printed
            .get(&Fact::ResultType(head))
            .context("diamond on another visit")?
    };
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
        let key = if c.printed.is_empty() {
            key
        } else {
            let k = *c.printed.get(&key).context("unknown product mark")?;
            match key {
                Fact::Element(_, i) => Fact::Element(k, i),
                Fact::At(..) | Fact::StoreAt(_) => Fact::Event(k),
                _ => bail!("wrong product mark"),
            }
        };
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
    grid.use_track(row, y, 15, 15)?;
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
        let key = mark.index('f', owner)?;
        let id = if c.printed.is_empty() {
            key
        } else {
            *c.printed
                .get(&Fact::Function(key))
                .context("call not on this path")?
        };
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
            if c.explained.contains(&event)
                && (tr.to == Subject::Call(id) || matches!(tr.word.claim, Claim::Tested { .. }))
            {
                mark.caption()?.verify(grid, [&tr.word])?;
            } else {
                let (name, site) = &c.calls[&id];
                let title = Sentence::at(
                    if c.printed.is_empty() {
                        Fact::Function(id)
                    } else {
                        Fact::Function(site.start)
                    },
                    Claim::Function(name.clone()),
                    *site,
                );
                let sign = tr
                    .sign
                    .as_ref()
                    .filter(|s| s.fact == title.fact)
                    .unwrap_or(&title);
                mark.caption()?.verify(grid, [sign])?;
            }
            tr.row
        } else {
            let caption = mark.caption()?;
            let event = match caption.items[0].fact {
                Fact::Event(k) if c.printed.is_empty() => k,
                fact @ (Fact::At(..) | Fact::StoreAt(_)) => {
                    *c.printed.get(&fact).context("sign on another path")?
                }
                _ => bail!("no evidence for free sign"),
            };
            let sign = c.free.get(&event).context("extra sign")?;
            ensure!(
                sign.call == id && seen.insert(event),
                "wrong or repeated free sign"
            );
            caption.verify(grid, [&sign.word])?;
            geo.date(event, y)?;
            sign.row
        };
        grid.use_track(row, y, 13, 13)?;
        mark.dates(row, row)?;
        mark.tag.finish()?;
    }
    ensure!(
        seen.len() == c.free.len() && free.len() == c.loose.len(),
        "missing free sign"
    );
    Ok(())
}

struct Frame<'a> {
    first: Slot,
    last: Slot,
    shade: Element<'a>,
    brace: Element<'a>,
}

fn frames<'a>(
    contract: &Contract,
    contents: &mut impl Iterator<Item = Element<'a>>,
) -> Result<Vec<Frame<'a>>> {
    let mut frames = vec![];
    for (&root, family) in &contract.places.families {
        let omitted = contract.omitted.contains(&root);
        ensure!(
            family
                .iter()
                .all(|s| contract.omitted.contains(s) == omitted),
            "missing group member"
        );
        if family.len() > 1 && !omitted {
            frames.push(Frame {
                first: root,
                last: family[family.len() - 1],
                shade: contents.next().context("missing group background")?,
                brace: contents.next().context("missing bracket")?,
            });
        }
    }
    Ok(frames)
}

// The bracket is itself a statement about which columns
// belong together. Measure it against the headings and the
// owner's closing dot, with its gutter inside the allotted room.
fn bracket(
    frame: Frame<'_>,
    edges: (Px, Px),
    close: Px,
    c: &Contract,
    y: Px,
    owner: u32,
) -> Result<()> {
    let Frame {
        first,
        last,
        shade,
        brace,
    } = frame;
    let side = |s: Slot| (8 * c.columns[s].label.width() as Px).max(42);
    let left = edges.0 - side(first);
    let right = edges.1 + side(last);
    let top = y - 27;
    let bottom = close + 12;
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

fn body(
    file: &File,
    grid: &mut Grid,
    member: &Member<'_>,
    group: Element<'_>,
    width: Px,
) -> Result<Bounds> {
    let owner = member.owner;
    let h = &member.visits[0];
    let contract = &member.contracts[0];
    let extended = branch::Gap::collect(
        file,
        member.f,
        &[(h, contract)],
        &member.forks,
        &member.occurrences,
    )?;
    let mut contents = group.children();
    let mut geo = Geometry::new(width, h, contract)?;
    let mut serial = 0;
    let mut columns = BTreeMap::new();
    let frames = frames(contract, &mut contents)?;
    for s in contract.places.order(contract.columns.len()) {
        let col = &contract.columns[s];
        if contract.omitted.contains(&s) {
            continue;
        }
        let m = Mark::read(
            contents.next().context("missing column")?,
            owner,
            &mut serial,
        )?;
        let x = m.header(grid, owner, contract, s, member.top)?;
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
    let mut edits = Edits::default();
    for (slot, axis) in columns {
        edits.measure(&axis.strokes, &contract.columns[slot])?;
        let states = dots(h, grid, &mut geo, slot, contract, axis.dots)
            .with_context(|| format!("dots of column {slot}"))?;
        lines.push((slot, states, axis.strokes));
    }
    for frame in frames {
        let close = *geo.closed.get(&frame.first).context("unclosed group")?;
        let edges = (geo.columns[&frame.first], geo.columns[&frame.last]);
        bracket(
            frame,
            edges,
            close,
            contract,
            grid.first(member.top) - 31,
            owner,
        )?;
    }
    // A self-transfer dates the move at the arrow and the write
    // at the dot. Either date may be required by another column.
    arrows(grid, &mut geo, owner, contract, routes)?;
    signs(grid, &mut geo, owner, contract, glyphs)?;
    edits.check(grid, &geo, h, &contract.omitted)?;
    let mut losses = geo.losses(h, contract)?;
    for (slot, mut states, paths) in lines {
        geo.states(h, contract, slot, &mut states)?;
        let invalid = losses.remove(&slot).unwrap_or_default();
        let extra = extended
            .range((slot, (0, None))..=(slot, (usize::MAX, Some(usize::MAX))))
            .map(|(&(_, k), v)| (k, v))
            .collect();
        let inside = Inside::read(member.f, h, contract, &geo, slot)?;
        strokes(
            grid,
            &edits,
            &inside,
            geo.columns[&slot],
            &invalid,
            &extra,
            states,
            &contract.columns[slot],
            paths,
        )
        .with_context(|| format!("lines of column {slot}"))?;
    }
    ensure!(losses.is_empty(), "unpaid loss on missing column");
    geo.finish(contract)
}

pub(super) fn inspect(
    file: &File,
    doc: &Document<'_>,
    members: Vec<Member<'_>>,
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
    for mut m in members {
        let group = groups.next().context("missing body")?;
        let mut tag = Tag::open(group, "g")?;
        tag.expect("data-rv-owner", m.owner.to_string())?;
        tag.finish()?;
        if group.has_children() {
            sizes.push((group.range().len(), m.owner));
        }
        let (top, bottom) = (m.top, m.f.body.block.last);
        let mut current = std::mem::take(grid);
        let (area, checked) = drawing::one(m.owner, move || {
            let area = if m.visits.len() == 1 {
                body(file, &mut current, &m, group, width)
            } else {
                branch::read(file, &mut current, &mut m, group, width)
            }
            .with_context(|| format!("body {}", m.owner))?;
            Ok((area, current))
        })?;
        *grid = checked;
        ensure!(
            area.left >= 12 && area.right <= width - 12,
            "clipped diagram"
        );
        while extents.peek().is_some_and(|&(_, end)| end < top) {
            extents.pop();
        }
        if let Some(&(right, _)) = extents.peek() {
            ensure!(right <= area.left, "overlapping functions");
        }
        extents.push((area.right, bottom));
    }
    ensure!(groups.next().is_none(), "extra body");
    grid.complete()?;
    Ok(sizes)
}
