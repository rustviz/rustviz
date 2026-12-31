//! Decode the cycle from the delivered group. Read the obligatory
//! visits from compiler evidence only. Consume the ink in layer
//! order, including every connector that has no caption.
use super::*;
use crate::steps::loops::{
    compiler::Program, Age, Arrival, Boundary, Demand, History as Cycle, Holding, Leg, Newline,
    Operation, Origin, Point, Question, Step,
};
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};

mod events;
mod ports;
mod questions;

fn end(s: Site) -> Site {
    Site {
        start: s.end - 1,
        first: s.last,
        end: s.end,
        last: s.last,
    }
}

// The serial order on one source row is fixed even if all the
// public operations, both ports and both closes occupy that row.
struct Dates {
    args: [Px; 2],
    arrivals: Px,
    read: Px,
    test: Px,
    actions: Vec<(usize, Px)>,
    back: Px,
    after: Px,
    close: [Px; 2],
}

impl Dates {
    fn new(grid: &mut Grid, p: &Program) -> Result<Self> {
        let mut previous = 0;
        let mut date = |row: usize| -> Result<Px> {
            let y = grid.first(row).max(previous + 36);
            grid.use_track(row, y)?;
            previous = y;
            Ok(y)
        };
        let args = [date(p.names[0].token.first)?, date(p.names[1].token.first)?];
        let s = &p.syntax;
        let row = s.test.first;
        let (arrivals, read, test) = (date(row)?, date(row)?, date(row)?);
        let mut actions = vec![];
        for action in &s.actions {
            let row = action.helper.first.max(action.variable.first);
            actions.push((row, date(row)?));
        }
        let back = date(s.body.last)?;
        let after = date(s.expression.last)?;
        let drop = date(s.outer.last)?;
        let close = [date(s.outer.last)?, drop];
        Ok(Self {
            args,
            arrivals,
            read,
            test,
            actions,
            back,
            after,
            close,
        })
    }
}

struct Reader<'a, 'doc> {
    grid: &'a Grid,
    program: &'a Program,
    history: &'a Cycle,
    owner: u32,
    labels: [&'a str; 2],
    helpers: BTreeMap<usize, String>,
    marks: roxmltree::Children<'doc, 'doc>,
    serial: usize,
    x: [Px; 2],
    dates: Dates,
    table: [Px; 3],
}

impl<'doc> Reader<'_, 'doc> {
    fn next(&mut self, kind: &str) -> Result<Mark<'doc>> {
        let el = self
            .marks
            .next()
            .with_context(|| format!("missing {kind}"))?;
        let m = Mark::read(el, self.owner, &mut self.serial)?;
        ensure!(m.kind == kind, "expected {kind}, found {}", m.kind);
        Ok(m)
    }

    fn name(&self, subject: Subject) -> Result<&str> {
        match subject {
            Subject::Slot(i) => self.labels.get(i).copied().context("slot"),
            Subject::Call(i) => self.helpers.get(&i).map(String::as_str).context("call"),
            Subject::Caller => Ok("caller"),
            _ => bail!("no construction"),
        }
    }

    fn subject(&self, mark: &mut Mark<'_>, subject: Subject) -> Result<()> {
        let key = subject.key(self.owner);
        mark.tag.expect("data-rv-var", &key)?;
        mark.tag.expect("data-hash", &key)?;
        mark.tag.expect("data-rv-label", self.name(subject)?)?;
        let color = match subject {
            Subject::Call(i) => self.grid.call_colors[&i],
            _ => subject.color(),
        };
        mark.tag.expect("style", ink(color))
    }

    fn claim(
        &mut self,
        kind: &str,
        subject: Option<Subject>,
        rows: (usize, usize),
        fact: Fact,
        text: &str,
        sites: &[Site],
    ) -> Result<Mark<'doc>> {
        let mut m = self.next(kind)?;
        if let Some(s) = subject {
            self.subject(&mut m, s)?;
        }
        m.dates(self.grid, rows.0, rows.1)?;
        m.caption()?.single(self.grid, fact, text, sites)?;
        Ok(m)
    }

    fn source(&self, origin: Origin) -> Result<Site> {
        let s = self.program.names[1].token;
        if origin.age == Age::Argument {
            ensure!(origin.site == s.start, "argument origin");
            return Ok(s);
        }
        self.program
            .syntax
            .actions
            .iter()
            .map(|a| a.variable)
            .find(|v| v.start == origin.site)
            .context("lost occurrence")
    }

    fn label(
        &self,
        label: Element<'_>,
        x: Px,
        y: Px,
        expected: &str,
        style: &str,
        right: bool,
    ) -> Result<()> {
        let mut t = Tag::open(label, "text")?;
        t.expect("style", style)?;
        t.expect("x", x.to_string())?;
        t.expect("y", y.to_string())?;
        if right {
            t.expect("text-anchor", "end")?;
        }
        t.finish()?;
        ensure!(text(label)? == expected, "expected {expected}");
        Ok(())
    }

    fn headings(&mut self, m: &Member<'_>) -> Result<Bounds> {
        let y = self.grid.first(m.top) - 31;
        let mut bounds = Bounds {
            left: Px::MAX,
            right: 0,
        };
        if let Some(name) = m.instance {
            let x = heading(
                self.marks.next().context("module")?,
                y,
                name,
                Title::Instance,
            )?;
            bounds.include(x, x + 16 * name.width() as Px + 16);
        }
        for slot in 0..2 {
            let name = self.labels[slot];
            let statement = match slot {
                0 => format!(
                    "{name} is an immutable bool binding. Passing it by value makes a copy."
                ),
                _ => format!(
                    "{name} is a mutable String binding. Passing it by value moves the String."
                ),
            };
            let mark = self.claim(
                "header",
                Some(Subject::Slot(slot)),
                (m.top, m.top),
                Fact::Heading(slot),
                &statement,
                &[self.program.names[slot].token],
            )?;
            mark.tag.finish()?;
            let [el] = children(mark.el)?;
            let x = heading(el, y, name, Title::Name)?;
            let half = 8 * name.width() as Px + 6;
            let left = x - half.max(64);
            ensure!(left >= bounds.right, "overlapping columns");
            bounds.include(left, x + half.max(106));
            self.x[slot] = x;
        }
        bounds.include(self.x[1], self.x[1] + 112 + self.table.iter().sum::<Px>());
        Ok(bounds)
    }
}

pub(super) fn read(
    file: &File,
    grid: &mut Grid,
    m: &Member<'_>,
    group: Element<'_>,
    width: Px,
) -> Result<Bounds> {
    let (p, proof) = m.iteration.context("missing compiler graph")?;
    let mut tag = Tag::open(group, "g")?;
    tag.expect("data-rv-owner", m.owner.to_string())?;
    tag.finish()?;
    let mut helpers = BTreeMap::new();
    for item in &p.syntax.actions {
        let mut offset = item.helper.start;
        let mut label = String::new();
        for token in tokenize(file.snippet(item.helper), FrontmatterAllowed::No) {
            let next = offset + token.len as usize;
            match token.kind {
                K::Ident | K::RawIdent | K::Colon | K::Lt | K::Gt | K::Comma => {
                    label.push_str(&file.text[offset..next])
                }
                K::Whitespace | K::BlockComment { .. } | K::LineComment { .. } => (),
                _ => bail!("callable path"),
            }
            offset = next;
        }
        helpers.insert(item.helper.start, label);
    }
    let labels = [p.names[0].label.as_str(), p.names[1].label.as_str()];
    let name = labels[1].width() as Px;
    let digits = file.lines.len().to_string().len() as Px;
    let dates = Dates::new(grid, p)?;
    let mut r = Reader {
        grid,
        program: p,
        history: &proof.observed,
        owner: m.owner,
        labels,
        helpers,
        marks: group.children(),
        serial: 0,
        x: [0; 2],
        dates,
        table: [(16 * name + 128).max(136 + 9 * digits), 184 + 16 * name, 84],
    };
    let area = r.headings(m)?;
    ensure!(area.left >= 12 && area.right + 12 <= width, "cropped cycle");
    r.questions()?;
    r.ports()?;
    r.table()?;
    r.events()?;
    ensure!(r.marks.next().is_none(), "unspent loop ink");
    Ok(area)
}
