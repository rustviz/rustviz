//! Read one ordered sequence of advances per product. A labelled
//! arrow has two incident dots, except at entry. A close has one dot
//! and no outgoing line. Consume every mark, including the connectors.
mod reading;
use super::*;
use crate::steps::{
    audit::parts::Case,
    parts::{Mode, Place},
};
use reading::verify;

struct Change {
    key: Fact,
    row: usize,
    from: Option<Slot>,
    to: Slot,
    event: &'static str,
    label: Option<String>,
    drop: bool,
    owner: Access,
}

impl Case {
    fn order(&self) -> Vec<Change> {
        let mutable = self.input.bindings[0].mutable;
        let mut complete = true;
        let mut active = BTreeSet::new();
        let brush = |full, free| match (full, free && mutable) {
            (false, _) => Access::None,
            (true, false) => Access::Read,
            (true, true) => Access::ReadWrite,
        };
        let mut effects = vec![Change {
            key: Fact::Receipt(0),
            row: self.input.bindings[0].name.token.first,
            from: None,
            to: 0,
            event: "init_ref_param",
            label: None,
            drop: false,
            owner: brush(true, true),
        }];
        for r in &self.history.receipts {
            let s = self.input.statements[r.into - 1];
            let (from, label) = match r.from {
                Place::Root(slot) => (slot, None),
                Place::Field(k) => (0, Some(self.path(k))),
            };
            let event = match r.mode {
                Mode::Move => {
                    complete = false;
                    "move"
                }
                Mode::Borrow => {
                    active.insert(r.into);
                    "borrow"
                }
                Mode::Copy => "copy",
            };
            effects.push(Change {
                key: Fact::Receipt(r.into),
                row: s.row,
                from: Some(from),
                to: r.into,
                event,
                label,
                drop: false,
                owner: brush(complete, active.is_empty()),
            });
            for (&id, loan) in self.history.loans.iter().filter(|(_, l)| l.last == r.into) {
                active.remove(&id);
                effects.push(Change {
                    key: Fact::Release(id),
                    row: s.inspection,
                    from: Some(r.into),
                    to: 0,
                    event: "end_borrow",
                    label: Some(self.path(loan.field)),
                    drop: false,
                    owner: brush(complete, active.is_empty()),
                });
            }
        }
        for c in &self.history.closes {
            effects.push(Change {
                key: Fact::End(c.slot),
                row: self.input.block.last,
                from: None,
                to: c.slot,
                event: "close",
                label: None,
                drop: !c.drops.is_empty(),
                owner: Access::None,
            });
        }
        effects
    }
}

fn who(m: &mut Mark<'_>, case: &Case, slot: Option<Slot>) -> Result<()> {
    let p = slot.map_or(Subject::Caller, Subject::Slot);
    let who = p.key(case.owner);
    m.tag.expect("data-rv-var", &who)?;
    m.tag.expect("data-hash", &who)?;
    m.tag
        .expect("data-rv-label", slot.map_or("caller", |s| case.name(s)))?;
    m.tag.expect("style", ink(p.color()))
}

fn route(mut m: Mark<'_>, grid: &Grid, case: &Case, c: &Change, x: &[Px], y: Px) -> Result<()> {
    who(&mut m, case, c.from)?;
    m.dates(grid, c.row, c.row)?;
    m.tag
        .expect("data-rv-to", Subject::Slot(c.to).key(case.owner))?;
    m.tag.expect("data-rv-to-label", case.name(c.to))?;
    m.tag.expect("data-rv-event", c.event)?;
    verify(m.caption()?, grid, &case.phrases(c.key, true))?;
    m.tag.finish()?;
    let to = x[c.to];
    let (path, end, angle) = match c.from.map(|s| x[s]) {
        None => (
            format!("{},{} {},{y} {},{y}", to + 34, y - 9, to + 34, to + 6),
            to + 6,
            "180.000",
        ),
        Some(a) if a > to => (format!("{},{y} {},{y}", a - 6, to + 6), to + 6, "180.000"),
        Some(a) if a < to => (format!("{},{y} {},{y}", a + 6, to - 6), to - 6, "0.000"),
        _ => bail!("field self-transfer"),
    };
    let mut children = m.el.children();
    let mut next = || children.next().context("missing arrow component");
    leaf(
        next()?,
        "polyline",
        &[("points", &path), ("class", "hit"), ("stroke-width", "11")],
    )?;
    let width = if matches!(c.event, "move" | "init_ref_param") {
        "4"
    } else {
        "2"
    };
    let mut shaft = vec![
        ("class", "shaft arrow-shaft"),
        ("points", path.as_str()),
        ("stroke-width", width),
    ];
    if matches!(c.event, "borrow" | "end_borrow") {
        shaft.push(("stroke-dasharray", "5 3"));
    }
    leaf(next()?, "polyline", &shaft)?;
    let turn = format!("translate({end} {y}) rotate({angle})");
    leaf(
        next()?,
        "polygon",
        &[
            ("class", "arrow-head"),
            ("points", "0,0 -9,-5 -9,5"),
            ("transform", &turn),
        ],
    )?;
    if let Some(label) = &c.label {
        let mid = heading(next()?, y - 9, label, false)?;
        let radius = 8 * label.width() as Px;
        ensure!(
            mid - radius >= x[0] + 20 && mid + radius <= x[1] - 20 && mid == (x[0] + x[1]) / 2,
            "field label clearance"
        );
    }
    ensure!(children.next().is_none(), "extra arrow component");
    Ok(())
}

#[derive(Default)]
struct Axis<'a> {
    states: BTreeMap<Px, Access>,
    lines: Vec<Mark<'a>>,
}

fn lines(grid: &Grid, case: &Case, slot: Slot, x: Px, axis: Axis<'_>) -> Result<()> {
    let mut boundaries: BTreeSet<_> = axis.states.keys().copied().collect();
    let mut hovers = BTreeMap::new();
    for g in case
        .history
        .gaps
        .iter()
        .filter(|g| g.at.before_brace.is_none() && slot <= g.at.after)
    {
        let start = grid.last(g.at.first - 1);
        let end = grid.first(g.at.last);
        ensure!(
            start < end && hovers.insert(start, (end, g)).is_none(),
            "nonempty gap"
        );
        boundaries.extend([start, end]);
    }
    let mut segments = axis.lines.into_iter();
    for (&a, &b) in boundaries.iter().zip(boundaries.iter().skip(1)) {
        let mut m = segments.next().context("missing segment")?;
        let (_, state) = axis
            .states
            .range(..=a)
            .next_back()
            .context("stroke before entry")?;
        let hit = if let Some((end, g)) = hovers.remove(&a) {
            ensure!(end == b && m.kind == "line", "failed to cover insertion");
            let answer = g
                .answers
                .iter()
                .find(|v| v.place == Place::Root(slot))
                .context("missing root")?;
            ensure!(
                answer.read == (*state != Access::None)
                    && answer.mutable == (*state == Access::ReadWrite),
                "wrong brush"
            );
            m.dates(grid, g.at.first - 1, g.at.last)?;
            verify(m.caption()?, grid, &case.gap(g, slot)?)?;
            true
        } else {
            ensure!(m.kind == "connector", "extra hover");
            m.tag.expect("pointer-events", "none")?;
            false
        };
        segment(m.el, m.tag, hit, (x, a), (x, b), *state)?;
    }
    ensure!(
        hovers.is_empty() && segments.next().is_none(),
        "unused or missing line"
    );
    Ok(())
}

pub(super) fn read(grid: &mut Grid, case: &Case, group: Element<'_>, width: Px) -> Result<Bounds> {
    let mut outer = Tag::open(group, "g")?;
    outer.expect("data-rv-owner", case.owner.to_string())?;
    outer.expect("data-rv-parts", "true")?;
    outer.finish()?;
    let mut contents = group.children();
    let mut bounds = Bounds {
        left: width,
        right: 0,
    };
    let mut serial = 0;
    let mut x = vec![];
    let baseline = grid.first(case.top) - 31;
    if let Some(instance) = &case.instance {
        let start = heading(
            contents.next().context("module name")?,
            baseline,
            instance,
            true,
        )?;
        bounds.include(start, start + 16 * instance.width() as Px + 16);
    }
    let mut axes = vec![];
    for s in 0..case.input.bindings.len() {
        let mut mark = Mark::read(
            contents.next().context("missing heading")?,
            case.owner,
            &mut serial,
        )?;
        ensure!(mark.kind == "header", "binding heading");
        who(&mut mark, case, Some(s))?;
        mark.dates(grid, case.top, case.top)?;
        verify(mark.caption()?, grid, &[case.title(s)])?;
        mark.tag.finish()?;
        let [node] = children(mark.el)?;
        let label = case.name(s);
        let cx = heading(node, baseline, label, false)?;
        let room = (8 * label.width() as Px + 4).max(52);
        ensure!(
            cx - room >= bounds.right && cx + room <= width,
            "column separation"
        );
        bounds.include(cx - room, cx + room);
        x.push(cx);
        axes.push(Axis::default());
    }
    let mut arrows = vec![];
    let mut dots = vec![];
    for el in contents {
        let mut m = Mark::read(el, case.owner, &mut serial)?;
        match m.kind {
            "line" | "connector" if arrows.is_empty() && dots.is_empty() => {
                let s = m.index('v', case.owner)?;
                let dst = axes.get_mut(s).context("unknown column")?;
                who(&mut m, case, Some(s))?;
                dst.lines.push(m);
            }
            "arrow" if dots.is_empty() => arrows.push(m),
            "dot" => dots.push(m),
            _ => bail!("unexpected mark or paint order"),
        }
    }
    let mut paths = arrows.into_iter();
    let mut marks = dots.into_iter();
    let mut previous = 0;
    for effect in case.order() {
        let mut endpoints = vec![effect.to];
        endpoints.extend(effect.from);
        endpoints.sort_unstable();
        let mut height = None;
        for slot in endpoints {
            let mut m = marks.next().context("missing dot")?;
            who(&mut m, case, Some(slot))?;
            m.dates(grid, effect.row, effect.row)?;
            verify(m.caption()?, grid, &case.dot_words(effect.key)?)?;
            if effect.drop {
                m.tag.expect("data-rv-drop", "true")?;
                m.tag.expect("data-rv-destruction", slot.to_string())?;
            }
            m.tag.finish()?;
            let y = dot(m.el, x[slot], effect.drop.then_some(true))?;
            grid.use_track(effect.row, y)?;
            ensure!(
                height.replace(y).is_none_or(|h| h == y),
                "disconnected endpoints"
            );
            let state = if slot == 0 {
                effect.owner
            } else {
                Access::Read
            };
            ensure!(
                axes[slot].states.insert(y, state).is_none(),
                "overlaid dots"
            );
        }
        let y = height.context("no endpoint")?;
        ensure!(
            y >= previous + 36 || previous == 0,
            "events or drops out of order"
        );
        previous = y;
        if !matches!(effect.key, Fact::End(_)) {
            route(
                paths.next().context("missing arrow")?,
                grid,
                case,
                &effect,
                &x,
                y,
            )?;
        }
        if let Fact::Receipt(id) = effect.key {
            for loan in case.history.loans.values().filter(|l| l.loss == Some(id)) {
                for &s in &loan.holders {
                    ensure!(
                        axes[s].states.insert(y, Access::None).is_none(),
                        "loss at an unrelated dot"
                    );
                }
            }
        }
    }
    ensure!(
        paths.next().is_none() && marks.next().is_none(),
        "extra effect"
    );
    for (s, axis) in axes.into_iter().enumerate() {
        lines(grid, case, s, x[s], axis).with_context(|| format!("lines of {}", case.name(s)))?;
    }
    Ok(bounds)
}
